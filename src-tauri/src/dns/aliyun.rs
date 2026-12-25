//! Alibaba Cloud DNS public zones, RPC 2015-01-09. Credentials stay in Rust.
use super::*;
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION};
use ring::{
    digest, hmac,
    rand::{SecureRandom, SystemRandom},
};
use std::{collections::BTreeMap, fmt::Write};
use time::OffsetDateTime;

const HOSTNAME: &str = "alidns.aliyuncs.com";
const VERSION: &str = "2015-01-09";
const SIGNED: &str =
    "host;x-acs-action;x-acs-content-sha256;x-acs-date;x-acs-signature-nonce;x-acs-version";
const ALGORITHM: &str = "ACS3-HMAC-SHA256";

fn sha256(bytes: &[u8]) -> String {
    hex::encode(digest::digest(&digest::SHA256, bytes))
}

// Construct the encoded query once. The bytes sent must match the canonical request.
fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => write!(&mut out, "%{b:02X}").unwrap(),
        }
    }
    out
}
fn query(params: &Value) -> Answer<String> {
    let ordered: BTreeMap<_, _> = params
        .as_object()
        .ok_or("请求参数格式无效")?
        .iter()
        .collect();
    let mut pairs = Vec::new();
    for (key, value) in ordered {
        if !value.is_string() && !value.is_number() {
            return Err("请求参数必须为字符串或数字".into());
        }
        pairs.push(format!("{}={}", encode(key), encode(&field(params, key))));
    }
    Ok(pairs.join("&"))
}
struct Rpc<'a> {
    host: &'a str,
    action: &'a str,
    version: &'a str,
    date: &'a str,
    nonce: &'a str,
    query: &'a str,
}
impl Rpc<'_> {
    // https://help.aliyun.com/zh/sdk/product-overview/v3-request-structure-and-signature
    fn headers(&self, id: &str, secret: &str) -> Answer<HeaderMap> {
        let payload = sha256(b"");
        let mut headers = HeaderMap::new();
        let mut canonical = String::new();
        for (name, value) in [
            ("host", self.host),
            ("x-acs-action", self.action),
            ("x-acs-content-sha256", payload.as_str()),
            ("x-acs-date", self.date),
            ("x-acs-signature-nonce", self.nonce),
            ("x-acs-version", self.version),
        ] {
            writeln!(&mut canonical, "{name}:{value}").unwrap();
            headers.insert(
                name,
                HeaderValue::from_str(value).map_err(|_| "签名请求头无效")?,
            );
        }
        let request = format!("POST\n/\n{}\n{canonical}\n{SIGNED}\n{payload}", self.query);
        let to_sign = format!("{ALGORITHM}\n{}", sha256(request.as_bytes()));
        let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
        let sig = hex::encode(hmac::sign(&key, to_sign.as_bytes()).as_ref());
        let mut authorization = HeaderValue::from_str(&format!(
            "{ALGORITHM} Credential={id},SignedHeaders={SIGNED},Signature={sig}"
        ))
        .map_err(|_| "AccessKey ID 格式不正确")?;
        authorization.set_sensitive(true);
        headers.insert(AUTHORIZATION, authorization);
        Ok(headers)
    }
}

fn timestamp(now: OffsetDateTime) -> String {
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        now.year(),
        now.month() as u8,
        now.day(),
        now.hour(),
        now.minute(),
        now.second()
    )
}
fn check_response(status: u16, result: Value) -> Answer<Value> {
    let code = field(&result, "Code");
    if (200..300).contains(&status) && code.is_empty() && result.is_object() {
        return Ok(result);
    }
    // Service messages can echo request values. Only expose the error code.
    let safe = if !code.is_empty()
        && code.len() < 96
        && code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        code.as_str()
    } else {
        "UnknownError"
    };
    let reason = match safe {
        s if s.starts_with("InvalidAccessKeyId") => "请检查 AccessKey ID 是否正确且已启用",
        s if s.contains("Signature") => "签名校验失败，请检查 AccessKey Secret 和系统时间",
        s if s.contains("Time") || s.contains("Expired") => "请求时间异常，请校准系统时钟",
        s if s.starts_with("Forbidden")
            || s.contains("Unauthorized")
            || s.contains("Denied")
            || status == 403 =>
        {
            "权限不足，请检查 RAM 用户的云解析 DNS 权限"
        }
        s if s.starts_with("Throttling") || status == 429 => "请求过于频繁，请稍后再试",
        s if s.contains("Duplicate") => "相同的解析记录已存在",
        s if s.contains("Conflict") => "解析记录冲突，请检查主机记录和类型",
        s if s.contains("TTL") => "TTL 超出当前套餐支持的范围",
        s if s.contains("Locked") => "记录已被锁定，请在阿里云控制台核实",
        s if s.contains("RecordId") => "记录不存在或已更改，请刷新后重试",
        s if s.contains("Invalid") => "请求参数无效，请检查填写的内容",
        _ => "请求未成功，请确认网络及账号状态",
    };
    Err(format!("阿里云 DNS · {reason}（{safe}，HTTP {status}）"))
}
fn parse_record(v: &Value, domain: &str) -> Answer<Record> {
    if let Some(zone) = v["DomainName"].as_str() {
        if !zone
            .trim_end_matches('.')
            .eq_ignore_ascii_case(domain.trim_end_matches('.'))
        {
            return Err("返回的域名与请求不一致，请刷新".into());
        }
    }
    let name = required(v, "RR")?;
    let kind = required(v, "Type")?.to_ascii_uppercase();
    let enabled = match required(v, "Status")?.to_ascii_lowercase().as_str() {
        "enable" | "enabled" => true,
        "disable" | "disabled" => false,
        _ => return Err("无法判断阿里云记录状态".into()),
    };
    let line = field(v, "Line");
    let protected = matches!(
        field(v, "Locked").to_ascii_lowercase().as_str(),
        "1" | "true"
    ) || (name == "@" && kind == "NS");
    Ok(Record {
        id: required(v, "RecordId")?,
        name,
        kind,
        value: required(v, "Value")?,
        line: if line == "default" || line.is_empty() {
            "默认".into()
        } else {
            line
        },
        ttl: required(v, "TTL")?
            .parse()
            .map_err(|_| "阿里云返回的 TTL 无效")?,
        mx: field(v, "Priority").parse().unwrap_or(0),
        remark: field(v, "Remark"),
        protected,
        enabled,
        weight: field(v, "Weight"),
    })
}
pub(super) fn write_params(
    domain: &str,
    form: &Draft,
    old: Option<&Record>,
) -> (&'static str, Value) {
    let line = if form.line == "默认" {
        "default"
    } else {
        &form.line
    };
    let mut params =
        json!({"RR":form.name,"Type":form.kind,"Value":form.value,"Line":line,"TTL":form.ttl});
    if form.kind == "MX" {
        params["Priority"] = json!(form.mx)
    }
    if let Some(r) = old {
        params["RecordId"] = json!(r.id);
        ("UpdateDomainRecord", params)
    } else {
        params["DomainName"] = json!(domain);
        ("AddDomainRecord", params)
    }
}

impl Session {
    pub(super) async fn ali_call(&self, action: &str, mut params: Value) -> Answer<Value> {
        if self.provider != Provider::Aliyun {
            return Err("服务商与请求不匹配".into());
        }
        let (id, secret) = self.token.split_once(',').ok_or("凭据格式无效")?;
        params["Lang"] = json!("zh");
        let query = query(&params)?;
        let mut nonce = [0u8; 16];
        SystemRandom::new()
            .fill(&mut nonce)
            .map_err(|_| "无法生成请求随机数")?;
        let headers = Rpc {
            host: HOSTNAME,
            action,
            version: VERSION,
            date: &timestamp(OffsetDateTime::now_utc()),
            nonce: &hex::encode(nonce),
            query: &query,
        }
        .headers(id, secret)?;
        let req = self
            .http
            .post(format!("https://{HOSTNAME}/?{query}"))
            .headers(headers)
            .header("accept", "application/json")
            .build()
            .map_err(|_| "无法构造阿里云 DNS 请求")?;
        #[cfg(test)]
        if let Some(mock) = &self.mock {
            let mut m = mock.lock().unwrap();
            let (expected, params, status, body) = m.pop_front().expect("unexpected API request");
            assert_eq!(req.headers()["x-acs-action"], expected);
            assert_eq!(req.url().host_str(), Some(HOSTNAME));
            assert_eq!(req.url().query(), Some(params.as_str()));
            return check_response(status, body);
        }
        let resp = self.http.execute(req).await.map_err(|e| {
            if e.is_timeout() {
                "阿里云 DNS 请求超时，请刷新核对后再试"
            } else {
                "无法连接阿里云 DNS，请检查网络和系统时间"
            }
        })?;
        let status = resp.status().as_u16();
        let result = resp
            .json()
            .await
            .map_err(|_| format!("无法读取阿里云 DNS 响应（HTTP {status}）"))?;
        check_response(status, result)
    }

    async fn ali_pages<T>(
        &self,
        zone: Option<&str>,
        parse: impl Fn(&Value) -> Answer<(String, T)>,
    ) -> Answer<Vec<T>> {
        let (action, outer, inner, size) = if zone.is_some() {
            ("DescribeDomainRecords", "DomainRecords", "Record", 500)
        } else {
            ("DescribeDomains", "Domains", "Domain", 100)
        };
        let mut seen = HashSet::new();
        let mut output = vec![];
        let mut page = 1u32;
        loop {
            let mut params = json!({"PageNumber":page,"PageSize":size});
            if let Some(domain) = zone {
                params["DomainName"] = json!(domain)
            }
            let res = self.ali_call(action, params).await?;
            let count: usize = required(&res, "TotalCount")?
                .parse()
                .map_err(|_| "阿里云未返回有效总数")?;
            if count == 0 && output.is_empty() {
                break;
            }
            let rows = res[outer][inner]
                .as_array()
                .ok_or("阿里云列表返回格式异常")?;
            if rows.is_empty() || output.len() + rows.len() > count {
                return Err("阿里云列表已更改，请刷新".into());
            }
            for row in rows {
                let (id, entry) = parse(row)?;
                if !seen.insert(id) {
                    return Err("阿里云分页存在重复条目，请刷新".into());
                }
                output.push(entry);
            }
            if output.len() == count {
                break;
            }
            page += 1;
        }
        Ok(output)
    }
    pub(super) async fn ali_domains(&self) -> Answer<Vec<Domain>> {
        self.ali_pages(None, |v| {
            // AliDNS uses the zone name rather than DomainId for record APIs.
            let name = required(v, "DomainName")?.trim().to_owned();
            if name.is_empty() {
                return Err("域名为空".into());
            }
            Ok((
                name.clone(),
                Domain {
                    id: name.clone(),
                    name,
                    ..Default::default()
                },
            ))
        })
        .await
    }
    pub(super) async fn ali_records(&self, domain: &str) -> Answer<Vec<Record>> {
        self.ali_pages(Some(domain), |v| {
            let row = parse_record(v, domain)?;
            Ok((row.id.clone(), row))
        })
        .await
    }
}

#[cfg(test)]
mod tests;
