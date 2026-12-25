//! Porkbun JSON API v3. See https://porkbun.com/api/json/v3/spec
use super::*;
use reqwest::header::HeaderValue;
use ring::rand::{SecureRandom, SystemRandom};

const BASE: &str = "https://api.porkbun.com/api/json/v3";
pub(super) const DISABLED: &str =
    "该域名未开放 API 访问。请在 Porkbun 的 Domain Management 中开启 API Access，再刷新域名列表。";
const TYPES: &[&str] = &[
    "A",
    "AAAA",
    "CNAME",
    "MX",
    "TXT",
    "SRV",
    "CAA",
    "ALIAS",
    "NS",
    "TLSA",
    "SSHFP",
    "HTTPS",
    "SVCB",
    "DS",
    "SMIMEA",
    "OPENPGPKEY",
];

pub(super) fn valid_keys(id: &str, secret: &str) -> bool {
    id.starts_with("pk1_")
        && secret.starts_with("sk1_")
        && id.len() > 4
        && secret.len() > 4
        && id.starts_with("pk1_sb_") == secret.starts_with("sk1_sb_")
        && [id, secret]
            .iter()
            .all(|s| s.bytes().all(|c| c.is_ascii_graphic() && c != b','))
}

fn credential(value: &str) -> Answer<HeaderValue> {
    let mut header = HeaderValue::from_str(value).map_err(|_| "Porkbun 密钥格式无效")?;
    header.set_sensitive(true);
    Ok(header)
}
fn response(status: u16, body: Value) -> Answer<Value> {
    if (200..300).contains(&status) && body["status"] == "SUCCESS" {
        return Ok(body);
    }
    // Raw messages can include account information or submitted record values.
    let raw = field(&body, "code");
    let code = if !raw.is_empty()
        && raw.len() <= 64
        && raw
            .bytes()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
    {
        raw.as_str()
    } else {
        "ERROR"
    };
    let message = match code {
        "API_ACCESS_DISABLED" => DISABLED,
        "IP_NOT_ALLOWED" => "当前 IP 不在密钥允许的范围内",
        "DOMAIN_NOT_ALLOWED" | "DOMAIN_NOT_FOUND" | "INVALID_DOMAIN" => {
            "请检查域名归属及密钥允许访问的域名"
        }
        "INSUFFICIENT_SCOPE" => "密钥权限不足，请检查读取和 DNS 修改权限",
        "DOMAIN_NOT_ACTIVE" => "该域名当前不可管理，请检查域名状态",
        "INVALID_RECORD_ID" => "记录已变化，请刷新后重试",
        "ZONE_RECORD_LIMIT" => "该域名的记录数量已达上限",
        "INVALID_TYPE" | "UNSUPPORTED_RECORD_TYPE" => "不支持该记录类型",
        "RATE_LIMIT_EXCEEDED" => "请求过于频繁，请稍后重试",
        s if s.starts_with("INVALID_API_KEY") || s == "API_KEY_REQUIRED" || status == 401 => {
            "请检查 API Key 和 Secret API Key 是否正确且配对"
        }
        _ if status == 403 => "请检查密钥权限及域名 API Access 设置",
        _ if status == 429 => "请求过于频繁，请稍后重试",
        _ if status >= 500 => "服务暂时不可用，请稍后刷新并核对结果",
        _ => "请求未成功，请检查密钥、域名权限、记录值和账号的最低 TTL",
    };
    Err(format!("Porkbun · {message}（{code}，HTTP {status}）"))
}

fn zone_name(name: &str) -> Answer<String> {
    let name = name.trim_end_matches('.');
    if name.is_empty()
        || name
            .split('.')
            .any(|l| l.is_empty() || !l.chars().all(|c| c.is_alphanumeric() || c == '-'))
    {
        return Err("Porkbun 返回了无效域名".into());
    }
    // Keep IDNs in the ASCII form expected in API paths.
    let url = reqwest::Url::parse(&format!("https://{name}/")).map_err(|_| "域名格式无效")?;
    url.domain()
        .map(str::to_owned)
        .ok_or_else(|| "域名无效".to_string())
}
fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.bytes().all(|b| b.is_ascii_digit())
}
fn parse_record(v: &Value, zone: &str) -> Answer<Record> {
    let id = required(v, "id")?;
    if !valid_id(&id) {
        return Err("Porkbun 记录 ID 无效".into());
    }
    let original = required(v, "name")?;
    let fqdn = original.trim_end_matches('.');
    // Match on a label boundary. The zone may be returned in Unicode even
    // though the API path uses Punycode, and host labels may contain * or _.
    let prefix = if fqdn == "@" {
        None
    } else {
        let n = zone.matches('.').count();
        let (prefix, suffix) = match fqdn.rmatch_indices('.').nth(n) {
            Some((i, _)) if i > 0 => (Some(&fqdn[..i]), &fqdn[i + 1..]),
            _ => (None, fqdn),
        };
        if !suffix.eq_ignore_ascii_case(zone) && zone_name(suffix)? != zone {
            return Err("Porkbun 返回的主机记录不属于当前域名，请刷新".into());
        }
        prefix
    };
    let name = prefix.unwrap_or("@").to_string();
    let kind = required(v, "type")?.to_ascii_uppercase();
    let protected =
        kind == "SOA" || (name == "@" && kind == "NS") || !TYPES.contains(&kind.as_str());
    let priority = field(v, "prio");
    let mx = if matches!(kind.as_str(), "MX" | "SRV") && !priority.is_empty() {
        priority.parse().map_err(|_| "Porkbun 记录优先级无效")?
    } else {
        0
    };
    Ok(Record {
        id,
        name,
        kind,
        protected,
        value: v["content"].as_str().ok_or("Porkbun 记录缺少内容")?.into(),
        line: "默认".into(),
        ttl: required(v, "ttl")?
            .parse()
            .map_err(|_| "Porkbun 记录 TTL 无效")?,
        mx,
        remark: field(v, "notes"),
        enabled: true,
        weight: String::new(),
    })
}

impl Session {
    async fn pork_call(&self, path: &str, body: Value) -> Answer<Value> {
        if self.provider != Provider::Porkbun {
            return Err("服务商与请求不匹配".into());
        }
        let (id, secret) = self.token.split_once(',').ok_or("凭据格式无效")?;
        if !valid_keys(id, secret) {
            return Err("Porkbun 密钥格式无效".into());
        }
        let mut builder = self
            .http
            .post(format!("{BASE}/{path}"))
            .header("X-API-Key", credential(id)?)
            .header("X-Secret-API-Key", credential(secret)?)
            .header("accept", "application/json")
            .json(&body);
        if path.starts_with("dns/") && !path.starts_with("dns/retrieve/") {
            let mut nonce = [0u8; 16];
            SystemRandom::new()
                .fill(&mut nonce)
                .map_err(|_| "无法生成请求标识")?;
            builder = builder.header("Idempotency-Key", hex::encode(nonce));
        }
        let req = builder.build().map_err(|_| "无法构造 Porkbun 请求")?;
        #[cfg(test)]
        if let Some(mock) = &self.mock {
            let (expected, params, status, result) = mock
                .lock()
                .unwrap()
                .pop_front()
                .expect("unexpected Porkbun call");
            assert_eq!(req.url().as_str(), format!("{BASE}/{expected}"));
            assert_eq!(req.method(), reqwest::Method::POST);
            for key in ["x-api-key", "x-secret-api-key"] {
                assert!(req.headers()[key].is_sensitive())
            }
            assert!(
                req.headers()["x-api-key"] == id && req.headers()["x-secret-api-key"] == secret
            );
            let sent: Value =
                serde_json::from_slice(req.body().unwrap().as_bytes().unwrap()).unwrap();
            assert_eq!(sent, serde_json::from_str::<Value>(&params).unwrap());
            return response(status, result);
        }
        let reply = self.http.execute(req).await.map_err(|e| {
            if e.is_timeout() {
                "Porkbun 请求超时，请刷新核对结果后再试"
            } else {
                "无法连接 Porkbun，请检查网络"
            }
        })?;
        let status = reply.status().as_u16();
        let result = reply
            .json()
            .await
            .map_err(|_| format!("无法读取 Porkbun 响应（HTTP {status}）"))?;
        response(status, result)
    }

    pub(super) async fn pork_domains(&self) -> Answer<Vec<Domain>> {
        let mut zones = Vec::new();
        let mut seen = HashSet::new();
        loop {
            let page = self
                .pork_call(
                    "domain/listAll",
                    json!({"start":zones.len(),"sortName":"domain","sortDirection":"asc"}),
                )
                .await?;
            let rows = page["domains"].as_array().ok_or("Porkbun 未返回域名列表")?;
            for row in rows {
                let name = required(row, "domain")?.trim_end_matches('.').to_string();
                let id = zone_name(&name)?;
                if !seen.insert(id.clone()) {
                    return Err("Porkbun 域名列表有重复，请刷新".into());
                }
                zones.push(Domain {
                    id,
                    name,
                    blocked: matches!(
                        field(row, "apiAccess").to_ascii_lowercase().as_str(),
                        "0" | "no" | "false"
                    ),
                    external: matches!(
                        field(row, "notLocal").to_ascii_lowercase().as_str(),
                        "1" | "yes" | "true"
                    ),
                });
            }
            if rows.len() < 1000 {
                break;
            }
        }
        zones.sort_by_key(|d| d.blocked);
        Ok(zones)
    }

    pub(super) async fn pork_records(&self, zone: &str) -> Answer<Vec<Record>> {
        let zone = zone_name(zone)?;
        let result = self
            .pork_call(&format!("dns/retrieve/{zone}"), json!({}))
            .await?;
        let mut ids = HashSet::new();
        let mut records = Vec::new();
        for raw in result["records"]
            .as_array()
            .ok_or("Porkbun 未返回记录列表")?
        {
            let record = parse_record(raw, &zone)?;
            if !ids.insert(record.id.clone()) {
                return Err("Porkbun 记录重复，请刷新".into());
            }
            records.push(record);
        }
        Ok(records)
    }

    pub(super) async fn pork_modify(
        &self,
        action: &str,
        id: &str,
        body: Value,
    ) -> Answer<Option<String>> {
        let zone = zone_name(&self.selected)?;
        let path = match action {
            "create" if id.is_empty() => format!("dns/create/{zone}"),
            "edit" | "delete" if valid_id(id) => format!("dns/{action}/{zone}/{id}"),
            _ => return Err("无效的 Porkbun 操作或记录 ID".into()),
        };
        let result = self.pork_call(&path, body).await?;
        let warned = result["warnings"].as_array().is_some_and(|a| !a.is_empty());
        Ok(warned
            .then(|| "Porkbun 已接受更改并返回提示，请在控制台检查权威 DNS 和实际解析结果".into()))
    }

    pub(super) async fn pork_save(
        &self,
        f: &Draft,
        old: Option<&Record>,
    ) -> Answer<Option<String>> {
        f.validate(Provider::Porkbun)?;
        if !TYPES.contains(&f.kind.as_str()) || f.line != "默认" {
            return Err("Porkbun 不支持此记录类型或线路".into());
        }
        let mut p = json!({});
        if old.is_none_or(|r| r.name != f.name) {
            p["name"] = json!(if f.name == "@" { "" } else { &f.name })
        }
        if old.is_none_or(|r| r.kind != f.kind) {
            p["type"] = json!(f.kind)
        }
        if old.is_none_or(|r| r.value != f.value || r.kind != f.kind) {
            p["content"] = json!(f.value)
        }
        if old.is_none_or(|r| r.ttl != f.ttl) {
            p["ttl"] = json!(f.ttl)
        }
        if matches!(f.kind.as_str(), "MX" | "SRV")
            && old.is_none_or(|r| r.mx != f.mx || r.kind != f.kind)
        {
            p["prio"] = json!(f.mx)
        }
        if old.map_or(!f.remark.is_empty(), |r| r.remark != f.remark) {
            p["notes"] = json!(f.remark)
        }
        if let Some(r) = old {
            if p == json!({}) {
                return Err("记录没有变化".into());
            }
            self.pork_modify("edit", &r.id, p).await
        } else {
            self.pork_modify("create", "", p).await
        }
    }
}

#[cfg(test)]
mod tests;
