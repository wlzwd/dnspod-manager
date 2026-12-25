use reqwest::{redirect::Policy, Client};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::HashSet, time::Duration};
use zeroize::Zeroizing;

mod aliyun;
mod porkbun;

#[cfg(test)]
type Mock = std::sync::Mutex<std::collections::VecDeque<(&'static str, String, u16, Value)>>;
pub type Answer<T> = Result<T, String>;
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Dnspod,
    Aliyun,
    Porkbun,
}
impl Provider {
    pub fn validate(self, id: &str, secret: &str) -> Answer<()> {
        let ok = !id.is_empty()
            && id.len() <= 128
            && !secret.is_empty()
            && secret.len() <= 1024
            && !secret
                .chars()
                .any(|c| c == ',' || c.is_whitespace() || c.is_control());
        match self {
            Self::Dnspod if ok && id.bytes().all(|c| c.is_ascii_digit()) => Ok(()),
            Self::Aliyun
                if ok
                    && id.bytes().all(|c| c.is_ascii_alphanumeric())
                    && id.bytes().any(|c| c.is_ascii_alphabetic()) =>
            {
                Ok(())
            }
            Self::Porkbun if ok && porkbun::valid_keys(id, secret) => Ok(()),
            Self::Porkbun => {
                Err("请输入配对的 Porkbun API Key（pk1_）和 Secret API Key（sk1_）".into())
            }
            Self::Dnspod => Err("请输入数字 API ID 和对应的 DNSPod Token".into()),
            Self::Aliyun => Err("请输入阿里云 AccessKey ID 和 AccessKey Secret".into()),
        }
    }
    fn mx_range(self) -> std::ops::RangeInclusive<u16> {
        match self {
            Self::Dnspod => 1..=20,
            Self::Aliyun => 1..=50,
            Self::Porkbun => 0..=u16::MAX,
        }
    }
}
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Eq, Debug)]
pub struct Domain {
    pub id: String,
    pub name: String,
    pub blocked: bool,
    pub external: bool,
}
#[derive(Serialize, Clone, Debug)]
pub struct Record {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub value: String,
    pub line: String,
    pub ttl: u32,
    pub mx: u16,
    pub remark: String,
    pub enabled: bool,
    pub protected: bool,
    #[serde(skip)]
    weight: String,
}
#[derive(Deserialize)]
pub struct Draft {
    name: String,
    kind: String,
    value: String,
    line: String,
    ttl: u32,
    mx: u16,
    remark: String,
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
pub enum Change {
    Create { form: Draft },
    Edit { id: String, form: Draft },
    Remove { id: String },
    Status { id: String, enabled: bool },
    Remark { id: String, remark: String },
}
pub struct Session {
    pub provider: Provider,
    http: Client,
    token: Zeroizing<String>,
    pub domains: Vec<Domain>,
    pub selected: String,
    pub records: Vec<Record>,
    #[cfg(test)]
    mock: Option<Mock>,
}
fn field(v: &Value, key: &str) -> String {
    match &v[key] {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}
fn required(v: &Value, key: &str) -> Answer<String> {
    let s = field(v, key);
    if s.is_empty() {
        Err(format!("服务商返回的数据缺少 {key}"))
    } else {
        Ok(s)
    }
}
fn record(v: &Value, ns: &[String]) -> Answer<Record> {
    let name = required(v, "name")?;
    let kind = required(v, "type")?.to_ascii_uppercase();
    let value = required(v, "value")?;
    let lower = value.trim().trim_end_matches('.').to_ascii_lowercase();
    let protected =
        name == "@" && kind == "NS" && (lower.contains(".dnspod.net") || ns.contains(&lower));
    let enabled = ["enabled", "status", "record_status"]
        .into_iter()
        .find_map(|k| match field(v, k).to_ascii_lowercase().as_str() {
            "enabled" | "enable" | "1" | "true" => Some(true),
            "disabled" | "disable" | "0" | "false" => Some(false),
            _ => None,
        })
        .unwrap_or(false);
    let line = field(v, "line");
    Ok(Record {
        id: required(v, "id")?,
        name,
        kind,
        value,
        line: if line.is_empty() {
            "默认".into()
        } else {
            line
        },
        ttl: required(v, "ttl")?.parse().map_err(|_| "记录的 TTL 无效")?,
        mx: field(v, "mx").parse().unwrap_or(0),
        remark: field(v, "remark"),
        enabled,
        protected,
        weight: field(v, "weight"),
    })
}
impl Draft {
    fn validate(&self, provider: Provider) -> Answer<()> {
        if self.name.trim().is_empty()
            || self.value.trim().is_empty()
            || self.line.trim().is_empty()
            || self.ttl == 0
        {
            return Err("请填写主机记录、线路、记录值及正整数 TTL".into());
        }
        match self.kind.as_str() {
            "NS" if matches!(provider, Provider::Aliyun | Provider::Porkbun)
                && self.name.trim() == "@" =>
            {
                Err("NS 委派请填写子域名，不能修改根域名 NS".into())
            }
            "A" if self.value.parse::<std::net::Ipv4Addr>().is_err() => {
                Err("请输入有效的 IPv4 地址".into())
            }
            "AAAA" if self.value.parse::<std::net::Ipv6Addr>().is_err() => {
                Err("请输入有效的 IPv6 地址".into())
            }
            "MX" if !provider.mx_range().contains(&self.mx) => {
                let range = provider.mx_range();
                Err(format!(
                    "MX 优先级应为 {} 至 {}",
                    range.start(),
                    range.end()
                ))
            }
            _ if self.kind.is_empty()
                || !self
                    .kind
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()) =>
            {
                Err("记录类型无效".into())
            }
            _ => Ok(()),
        }
    }
    fn matches(&self, old: &Record) -> bool {
        self.name == old.name
            && self.kind == old.kind
            && self.value == old.value
            && self.ttl == old.ttl
            && self.line == old.line
            && (self.kind != "MX" || self.mx == old.mx)
    }
    fn params(&self, domain: &str, old: Option<&Record>) -> Value {
        let mut p = json!({"domain_id":domain,"sub_domain":self.name,"record_type":self.kind,
            "record_line":self.line,"value":self.value,"ttl":self.ttl});
        if self.kind == "MX" {
            p["mx"] = json!(self.mx)
        }
        if let Some(o) = old {
            p["record_id"] = json!(o.id);
            p["status"] = json!(if o.enabled { "enable" } else { "disable" });
            if !o.weight.is_empty() && o.weight != "0" {
                p["weight"] = json!(o.weight)
            }
        }
        p
    }
}
fn eligible<'a>(records: &'a [Record], id: &str) -> Answer<&'a Record> {
    let r = records
        .iter()
        .find(|r| r.id == id)
        .ok_or("列表已更新，请刷新后重试")?;
    if r.protected {
        Err("此记录受保护，不能修改、删除、切换状态或更改备注".into())
    } else {
        Ok(r)
    }
}
fn more(page: &Value, key: &str, total: usize, n: usize) -> bool {
    if n == 0 {
        return false;
    }
    field(&page["info"], key)
        .parse::<usize>()
        .map(|count| total < count)
        .unwrap_or(n >= 100)
}
impl Session {
    pub async fn connect(provider: Provider, token: Zeroizing<String>) -> Answer<Self> {
        let (id, secret) = token.split_once(',').ok_or("凭据格式错误")?;
        provider.validate(id, secret)?;
        let http = Client::builder()
            .https_only(true)
            .redirect(Policy::none())
            .timeout(Duration::from_secs(15))
            .user_agent(format!(
                "DNSHub/{} ({})",
                env!("CARGO_PKG_VERSION"),
                option_env!("DNSHUB_CONTACT").unwrap_or("your_email@example.com")
            ))
            .build()
            .map_err(|_| "无法初始化 HTTPS 客户端")?;
        let mut s = Self {
            provider,
            http,
            token,
            domains: vec![],
            selected: String::new(),
            records: vec![],
            #[cfg(test)]
            mock: None,
        };
        s.domains = s.list_domains().await?;
        Ok(s)
    }
    async fn post(&self, action: &str, mut p: Value) -> Answer<Value> {
        if self.provider != Provider::Dnspod {
            return Err("服务商与请求不匹配".into());
        }
        p["format"] = json!("json");
        p["lang"] = json!("cn");
        p["error_on_empty"] = json!("no");
        p["login_token"] = Value::String(self.token.to_string());
        let resp = self
            .http
            .post(format!("https://dnsapi.cn/{action}"))
            .form(&p)
            .send()
            .await
            .map_err(|e| {
                if e.is_timeout() {
                    "DNSPod 请求超时，请刷新核对后再试"
                } else {
                    "无法连接 DNSPod，请检查网络和系统时间"
                }
            })?;
        if !resp.status().is_success() {
            return Err(format!("DNSPod 返回 HTTP {}", resp.status()));
        }
        let result: Value = resp
            .json()
            .await
            .map_err(|_| "无法读取 DNSPod 返回的数据")?;
        let code = field(&result["status"], "code");
        if code == "1" {
            return Ok(result);
        }
        if action == "Domain.List" && code == "9" {
            return Ok(json!({"domains":[]}));
        }
        let mut message = field(&result["status"], "message");
        if let Some((_, secret)) = self.token.split_once(',') {
            message = message.replace(secret, "••••")
        }
        Err(if message.is_empty() {
            "DNSPod 返回了未知错误".into()
        } else {
            format!("{message}（{code}）")
        })
    }
    pub async fn list_domains(&self) -> Answer<Vec<Domain>> {
        if self.provider == Provider::Porkbun {
            return self.pork_domains().await;
        }
        if self.provider == Provider::Aliyun {
            return self.ali_domains().await;
        }
        let mut result = vec![];
        let mut ids = HashSet::new();
        loop {
            let page = self
                .post("Domain.List", json!({"offset":result.len(),"length":100}))
                .await?;
            let rows = page["domains"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default();
            for row in rows {
                let id = required(row, "id")?;
                if !ids.insert(id.clone()) {
                    return Err("域名列表已变动，请重新刷新".into());
                }
                result.push(Domain {
                    id,
                    name: required(row, "name")?,
                    ..Default::default()
                });
            }
            if !more(&page, "domain_total", result.len(), rows.len()) {
                break;
            }
        }
        Ok(result)
    }
    // A cached row is only a hint. Both fields must match the freshly authenticated zone.
    pub async fn load_cached(&mut self, id: &str, name: &str) -> Answer<Vec<Record>> {
        if !self
            .domains
            .iter()
            .any(|d| d.id == id && d.name.eq_ignore_ascii_case(name))
        {
            return Err("该域名已变更或不再可用，请刷新“我的域名”".into());
        }
        self.load(id).await
    }
    pub async fn load(&mut self, domain: &str) -> Answer<Vec<Record>> {
        let zone = self
            .domains
            .iter()
            .find(|d| d.id == domain)
            .ok_or("请重新选择域名")?;
        self.records.clear();
        self.selected.clear();
        if zone.blocked {
            return Err(porkbun::DISABLED.into());
        }
        let records = match self.provider {
            Provider::Porkbun => self.pork_records(domain).await?,
            Provider::Aliyun => self.ali_records(domain).await?,
            Provider::Dnspod => self.dnspod_records(domain).await?,
        };
        self.selected = domain.into();
        self.records = records.clone();
        Ok(records)
    }
    async fn dnspod_records(&self, domain: &str) -> Answer<Vec<Record>> {
        let mut result = vec![];
        let mut ids = HashSet::new();
        loop {
            let page = self
                .post(
                    "Record.List",
                    json!({"domain_id":domain,"offset":result.len(),"length":100}),
                )
                .await?;
            let ns: Vec<String> = page["domain"]["dnspod_ns"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|n| {
                    n.as_str()
                        .map(|s| s.trim_end_matches('.').to_ascii_lowercase())
                })
                .collect();
            let rows = page["records"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default();
            for row in rows {
                let r = record(row, &ns)?;
                if !ids.insert(r.id.clone()) {
                    return Err("解析列表已变动，请刷新后重试".into());
                }
                result.push(r);
            }
            if !more(&page, "record_total", result.len(), rows.len()) {
                break;
            }
        }
        Ok(result)
    }
    async fn set_remark(&self, id: &str, remark: &str) -> Answer<()> {
        if self.provider == Provider::Aliyun {
            self.ali_call(
                "UpdateDomainRecordRemark",
                json!({"RecordId":id,"Remark":remark}),
            )
            .await?;
            return Ok(());
        }
        self.post(
            "Record.Remark",
            json!({"domain_id":self.selected,"record_id":id,"remark":remark}),
        )
        .await
        .map(|_| ())
    }
    async fn save(&self, form: Draft, old: Option<&Record>) -> Answer<Option<String>> {
        if self.provider == Provider::Porkbun {
            return self.pork_save(&form, old).await;
        }
        let changed = old.is_none_or(|r| !form.matches(r));
        let note_changed = old.map_or(!form.remark.is_empty(), |r| r.remark != form.remark);
        if !changed && !note_changed {
            return Err("记录没有变化".into());
        }
        let mut id = old.map(|r| r.id.clone()).unwrap_or_default();
        if changed {
            form.validate(self.provider)?;
            if self.provider == Provider::Aliyun {
                let (action, params) = aliyun::write_params(&self.selected, &form, old);
                let res = self.ali_call(action, params).await?;
                if old.is_none() {
                    id = field(&res, "RecordId")
                }
            } else {
                let res = self
                    .post(
                        if old.is_some() {
                            "Record.Modify"
                        } else {
                            "Record.Create"
                        },
                        form.params(&self.selected, old),
                    )
                    .await?;
                if old.is_none() {
                    id = field(&res["record"], "id")
                }
            }
        }
        if note_changed {
            if id.is_empty() {
                return Ok(Some("记录已创建，未返回记录 ID，请刷新后补充备注".into()));
            }
            if let Err(e) = self.set_remark(&id, &form.remark).await {
                if changed {
                    return Ok(Some(format!("解析记录已保存，备注更新失败。{e}")));
                }
                return Err(e);
            }
        }
        Ok(None)
    }
    pub async fn apply(&mut self, domain: &str, change: Change) -> Answer<Option<String>> {
        if domain.is_empty() || domain != self.selected {
            return Err("当前域名已改变，请刷新后重试".into());
        }
        let outcome = match change {
            Change::Create { form } => self.save(form, None).await?,
            Change::Edit { id, form } => {
                self.save(form, Some(eligible(&self.records, &id)?)).await?
            }
            Change::Remove { id } => {
                eligible(&self.records, &id)?;
                match self.provider {
                    Provider::Porkbun => self.pork_modify("delete", &id, json!({})).await?,
                    Provider::Aliyun => {
                        self.ali_call("DeleteDomainRecord", json!({"RecordId":id}))
                            .await?;
                        None
                    }
                    Provider::Dnspod => {
                        self.post("Record.Remove", json!({"domain_id":domain,"record_id":id}))
                            .await?;
                        None
                    }
                }
            }
            Change::Status { id, enabled } => {
                let old = eligible(&self.records, &id)?;
                if old.enabled == enabled {
                    return Err("记录状态没有变化".into());
                }
                match self.provider {
                    Provider::Porkbun=>return Err("Porkbun 不支持单条记录启停".into()),
                    Provider::Aliyun => self.ali_call("SetDomainRecordStatus",json!({"RecordId":id,"Status":if enabled{"Enable"}else{"Disable"}})).await?,
                    Provider::Dnspod => self.post("Record.Status",json!({"domain_id":domain,"record_id":id,"status":if enabled{"enable"}else{"disable"}})).await?,
                };
                None
            }
            Change::Remark { id, remark } => {
                let old = eligible(&self.records, &id)?;
                if old.remark == remark {
                    return Err("备注没有变化".into());
                }
                if self.provider == Provider::Porkbun {
                    self.pork_modify("edit", &id, json!({"notes":remark}))
                        .await?
                } else {
                    self.set_remark(&id, &remark).await?;
                    None
                }
            }
        };
        self.selected.clear();
        self.records.clear();
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row() -> Value {
        json!({"id":42,"name":"@","type":"ns","value":"F1g1ns1.DNSPod.Net.","ttl":"600","enabled":"0","status":"enabled"})
    }
    #[test]
    fn protects_ns() {
        let r = record(&row(), &[]).unwrap();
        assert!(r.protected);
        assert!(!r.enabled);
        assert!(eligible(&[r], "42").is_err());
    }
    #[test]
    fn protects_provider_names() {
        let mut v = row();
        v["value"] = json!("ns1.dnsv5.com.");
        assert!(record(&v, &["ns1.dnsv5.com".into()]).unwrap().protected);
    }
    #[test]
    fn delegated_ns() {
        let mut v = row();
        v["name"] = json!("team");
        v["enabled"] = Value::Null;
        v["status"] = Value::Null;
        v["record_status"] = json!("enable");
        let r = record(&v, &[]).unwrap();
        assert!(r.enabled && !r.protected);
        assert!(eligible(&[r], "43").is_err());
    }
    #[test]
    fn preserves_line_and_state() {
        let mut v = row();
        v["type"] = json!("MX");
        v["line"] = json!("电信");
        v["mx"] = json!("10");
        let r = record(&v, &[]).unwrap();
        let d = Draft {
            name: r.name.clone(),
            value: r.value.clone(),
            ttl: 600,
            kind: "MX".into(),
            line: r.line.clone(),
            mx: 10,
            remark: "邮件".into(),
        };
        assert!(d.matches(&r));
        let p = d.params("1", Some(&r));
        assert_eq!(p["record_line"], "电信");
        assert_eq!(p["status"], "disable");
        assert_eq!(p["mx"], 10);
    }
    #[test]
    fn valid_form_encoding_and_mx_range() {
        let mut form = Draft {
            name: "@".into(),
            kind: "MX".into(),
            line: "默认".into(),
            value: "mail.example.org".into(),
            ttl: 600,
            mx: 21,
            remark: "".into(),
        };
        assert!(form.validate(Provider::Dnspod).is_err());
        form.mx = 20;
        assert!(form.validate(Provider::Dnspod).is_ok());
        let p = form.params("42", None);
        let request = Client::new()
            .post("https://dnsapi.cn/Record.Create")
            .form(&p)
            .build()
            .unwrap();
        let body = std::str::from_utf8(request.body().unwrap().as_bytes().unwrap()).unwrap();
        assert!(
            body.contains("mx=20")
                && body.contains("sub_domain=%40")
                && body.contains("record_line=%E9%BB%98%E8%AE%A4")
        );
    }
    #[tokio::test]
    async fn protected_operations_never_reach_network() {
        let mut s = Session {
            provider: Provider::Dnspod,
            http: Client::new(),
            token: Zeroizing::new(String::new()),
            domains: vec![],
            selected: "1".into(),
            records: vec![record(&row(), &[]).unwrap()],
            mock: None,
        };
        let draft = Draft {
            name: "@".into(),
            kind: "A".into(),
            value: "192.0.2.1".into(),
            line: "默认".into(),
            ttl: 600,
            mx: 0,
            remark: String::new(),
        };
        for change in [
            Change::Remove { id: "42".into() },
            Change::Edit {
                id: "42".into(),
                form: draft,
            },
            Change::Status {
                id: "42".into(),
                enabled: true,
            },
            Change::Remark {
                id: "42".into(),
                remark: "test".into(),
            },
        ] {
            assert!(s.apply("1", change).await.unwrap_err().contains("受保护"));
        }
        assert!(s
            .apply("2", Change::Remove { id: "42".into() })
            .await
            .unwrap_err()
            .contains("域名"));
    }
    #[test]
    fn pages() {
        let v = json!({"info":{"record_total":"101"}});
        assert!(more(&v, "record_total", 100, 100));
        assert!(!more(&v, "record_total", 101, 1));
        assert!(!more(&v, "record_total", 0, 0));
    }
}
