use super::*;

#[test]
fn official_acs3_example() {
    // Alibaba Cloud OpenAPI V3 example. The documented values are placeholders.
    let headers = Rpc {
        host: "ecs.cn-shanghai.aliyuncs.com",
        action: "RunInstances",
        version: "2014-05-26",
        date: "2023-10-26T10:22:32Z",
        nonce: "3156853299f313e23d1673dc12e1703d",
        query: "ImageId=win2019_1809_x64_dtc_zh-cn_40G_alibase_20230811.vhd&RegionId=cn-shanghai",
    }
    .headers("YourAccessKeyId", "YourAccessKeySecret")
    .unwrap();
    assert!(headers[AUTHORIZATION].is_sensitive());
    assert_eq!(
        headers[AUTHORIZATION]
            .to_str()
            .unwrap()
            .split("Signature=")
            .last(),
        Some("06563a9e1b43f5dfe96b81484da74bceab24a1d853912eee15083a6f0f3283c0")
    );
}
#[test]
fn protect_root_and_allow_ns_delegation() {
    let mut rec = row();
    rec["Type"] = json!("NS");
    assert!(parse_record(&rec, ZONE).unwrap().protected);
    let mut form = mx();
    form.kind = "NS".into();
    assert!(form.validate(Provider::Aliyun).is_err());
    form.name = "test".into();
    assert!(form.validate(Provider::Aliyun).is_ok());
    let (_, params) = write_params(ZONE, &form, None);
    assert!(params.get("Priority").is_none());
}
#[test]
fn encoding_and_validation() {
    assert_eq!(
        query(&json!({"Value":"测 +*&=~","RR":"@"})).unwrap(),
        "RR=%40&Value=%E6%B5%8B%20%2B%2A%26%3D~"
    );
    assert_eq!(
        timestamp(OffsetDateTime::UNIX_EPOCH),
        "1970-01-01T00:00:00Z"
    );
    assert!(Provider::Aliyun.validate("12345", "token").is_err());
    assert!(Provider::Dnspod.validate("someId", "secret").is_err());
    assert!(Provider::Aliyun.validate("someId", "secret").is_ok());
    assert!(Provider::Aliyun.validate("someId", "a,b").is_err());
    let message = check_response(
        403,
        json!({"Code":"Forbidden.RAM","Message":"sensitive value"}),
    )
    .unwrap_err();
    assert!(message.contains("RAM") && !message.contains("sensitive"));
}

const ZONE: &str = "example.com";
fn session() -> Session {
    Session {
        provider: Provider::Aliyun,
        http: Client::new(),
        token: Zeroizing::new("testId,dummy".into()),
        domains: vec![],
        selected: ZONE.into(),
        records: vec![],
        mock: Some(Mock::default()),
    }
}
fn queue(s: &Session, action: &'static str, q: &str, status: u16, body: Value) {
    s.mock
        .as_ref()
        .unwrap()
        .lock()
        .unwrap()
        .push_back((action, q.into(), status, body))
}
fn row() -> Value {
    json!({"RecordId":"42","DomainName":ZONE,"RR":"@","Type":"MX","Priority":50,"Line":"default",
        "TTL":600,"Value":"mail.example.com","Remark":"old","Locked":false,"Status":"Enable"})
}
fn filled() -> Session {
    let mut s = session();
    s.records.push(parse_record(&row(), ZONE).unwrap());
    s
}
fn mx() -> Draft {
    Draft {
        name: "@".into(),
        kind: "MX".into(),
        value: "mail.example.com".into(),
        line: "默认".into(),
        ttl: 600,
        mx: 50,
        remark: "新".into(),
    }
}
#[tokio::test]
async fn lists_all_pages_and_empty_zones() {
    let mut s = session();
    for (i, name) in [ZONE, "example.org"].into_iter().enumerate() {
        queue(
            &s,
            "DescribeDomains",
            &format!("Lang=zh&PageNumber={}&PageSize=100", i + 1),
            200,
            json!({"TotalCount":2,"Domains":{"Domain":[{"DomainName":name}]}}),
        );
    }
    s.domains = s.list_domains().await.unwrap();
    assert_eq!(s.domains[0].id, ZONE);
    assert_eq!(s.domains[1].name, "example.org");
    let mut locked = row();
    locked["RecordId"] = json!("43");
    locked["Locked"] = json!(true);
    locked["Status"] = json!("Disable");
    for (i, record) in [row(), locked].into_iter().enumerate() {
        queue(
            &s,
            "DescribeDomainRecords",
            &format!(
                "DomainName=example.com&Lang=zh&PageNumber={}&PageSize=500",
                i + 1
            ),
            200,
            json!({"TotalCount":"2","DomainRecords":{"Record":[record]}}),
        );
    }
    let rows = s.load(ZONE).await.unwrap();
    assert_eq!(rows[0].mx, 50);
    assert!(rows[0].enabled && !rows[0].protected);
    assert!(!rows[1].enabled && rows[1].protected);
    assert!(s
        .apply(ZONE, Change::Remove { id: "43".into() })
        .await
        .is_err());
    assert!(s
        .apply("example.org", Change::Remove { id: "42".into() })
        .await
        .is_err());
    queue(
        &s,
        "DescribeDomainRecords",
        "DomainName=example.org&Lang=zh&PageNumber=1&PageSize=500",
        200,
        json!({"TotalCount":0}),
    );
    assert!(s.load("example.org").await.unwrap().is_empty());
    assert!(s.records.is_empty());
}
#[tokio::test]
async fn create_preserves_partial_success_and_invalidates_cache() {
    let mut s = filled();
    let form = mx();
    assert!(form.validate(Provider::Dnspod).is_err());
    let mut invalid = mx();
    invalid.mx = 51;
    assert!(invalid.validate(Provider::Aliyun).is_err());
    queue(&s,"AddDomainRecord","DomainName=example.com&Lang=zh&Line=default&Priority=50&RR=%40&TTL=600&Type=MX&Value=mail.example.com",200,json!({"RecordId":"21"}));
    queue(
        &s,
        "UpdateDomainRecordRemark",
        "Lang=zh&RecordId=21&Remark=%E6%96%B0",
        403,
        json!({"Code":"Forbidden.RAM"}),
    );
    let warning = s
        .apply(ZONE, Change::Create { form })
        .await
        .unwrap()
        .unwrap();
    assert!(warning.contains("备注更新失败"));
    assert!(s.selected.is_empty() && s.records.is_empty());
}
#[tokio::test]
async fn update_status_clear_note_and_delete() {
    let id = || "42".to_owned();
    let mut s = filled();
    let mut form = mx();
    form.line = "telecom".into();
    form.remark = "old".into();
    s.records[0].line = form.line.clone();
    form.ttl = 900;
    queue(&s,"UpdateDomainRecord","Lang=zh&Line=telecom&Priority=50&RR=%40&RecordId=42&TTL=900&Type=MX&Value=mail.example.com",200,json!({"RecordId":"42"}));
    s.apply(ZONE, Change::Edit { id: id(), form })
        .await
        .unwrap();
    for (action, params, change) in [
        (
            "SetDomainRecordStatus",
            "Lang=zh&RecordId=42&Status=Disable",
            Change::Status {
                id: id(),
                enabled: false,
            },
        ),
        (
            "UpdateDomainRecordRemark",
            "Lang=zh&RecordId=42&Remark=",
            Change::Remark {
                id: id(),
                remark: String::new(),
            },
        ),
        (
            "DeleteDomainRecord",
            "Lang=zh&RecordId=42",
            Change::Remove { id: id() },
        ),
    ] {
        let mut s = filled();
        queue(&s, action, params, 200, json!({"RequestId":"test"}));
        s.apply(ZONE, change).await.unwrap();
        assert!(s.mock.unwrap().into_inner().unwrap().is_empty());
    }
}
#[tokio::test]
async fn bad_responses_and_wrong_provider_are_rejected() {
    let mut s = session();
    assert!(parse_record(&row(), "example.org").is_err());
    let mut bad = row();
    bad["Status"] = json!("unknown");
    assert!(parse_record(&bad, ZONE).is_err());
    queue(
        &s,
        "DescribeDomains",
        "Lang=zh&PageNumber=1&PageSize=100",
        200,
        json!({"TotalCount":2,"Domains":{"Domain":[{"DomainName":ZONE},{"DomainName":ZONE}]}}),
    );
    assert!(s.list_domains().await.is_err());
    assert!(s.post("Domain.List", json!({})).await.is_err());
    s.provider = Provider::Dnspod;
    assert!(s.ali_call("DescribeDomains", json!({})).await.is_err());
}
