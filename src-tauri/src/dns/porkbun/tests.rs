use super::*;
const ZONE: &str = "example.com";

fn session() -> Session {
    Session {
        provider: Provider::Porkbun,
        http: Client::new(),
        token: Zeroizing::new("pk1_sb_fixture,sk1_sb_dummy".into()),
        domains: vec![Domain {
            id: ZONE.into(),
            name: ZONE.into(),
            ..Default::default()
        }],
        selected: ZONE.into(),
        records: vec![],
        mock: Some(Mock::default()),
    }
}
fn queue(s: &Session, path: &'static str, body: Value, reply: Value) {
    s.mock
        .as_ref()
        .unwrap()
        .lock()
        .unwrap()
        .push_back((path, body.to_string(), 200, reply))
}
fn filled() -> Session {
    let mut s = session();
    s.records.push(parse_record(&json!({"id":"9007199254740993","name":"www.example.com.","type":"MX","content":"mail.example.com","ttl":"600","prio":"0","notes":"old"}),ZONE).unwrap());
    s
}
fn draft() -> Draft {
    Draft {
        name: "@".into(),
        kind: "MX".into(),
        value: "mail.example.com".into(),
        ttl: 600,
        mx: 0,
        line: "默认".into(),
        remark: "邮件".into(),
    }
}
#[test]
fn keys_errors_and_scope() {
    assert!(Provider::Porkbun
        .validate("pk1_sample", "sk1_sample")
        .is_ok());
    assert!(Provider::Porkbun
        .validate("pk1_sb_test", "sk1_sb_sample")
        .is_ok());
    for pair in [
        ("pk1_sb_test", "sk1_test"),
        ("123", "token"),
        ("sk1_test", "pk1_test"),
        ("pk1_bad\n", "sk1_test"),
    ] {
        assert!(Provider::Porkbun.validate(pair.0, pair.1).is_err())
    }
    let err = response(
        200,
        json!({"status":"ERROR","message":"user-secret","code":"API_ACCESS_DISABLED"}),
    )
    .unwrap_err();
    assert!(err.contains("API Access") && !err.contains("user-secret"));
    assert!(response(403, json!({"status":"SUCCESS"})).is_err());
    assert!(response(200, json!({})).is_err());
    assert!(zone_name("evil.test/../abc").is_err());
}
#[tokio::test]
async fn switching_rechecks_live_zone_and_nonmatching_provider() {
    let mut s = session();
    assert!(s
        .load_cached(ZONE, "different.test")
        .await
        .unwrap_err()
        .contains("已变更"));
    assert!(s.load_cached("invalid", ZONE).await.is_err());
    s.domains[0].blocked = true;
    assert!(s
        .load_cached(ZONE, ZONE)
        .await
        .unwrap_err()
        .contains("API Access"));
    s.domains[0].blocked = false;
    queue(
        &s,
        "dns/retrieve/example.com",
        json!({}),
        json!({"status":"SUCCESS","records":[]}),
    );
    assert!(s.load_cached(ZONE, "EXAMPLE.COM").await.unwrap().is_empty());
    let mut slot = Some(crate::Active {
        session: s,
        stamp: None,
    });
    assert!(crate::current(&mut slot, Provider::Aliyun).is_err());
    assert_eq!(
        crate::current(&mut slot, Provider::Porkbun)
            .unwrap()
            .session
            .selected,
        ZONE
    );
}

#[tokio::test]
async fn pagination_and_api_opt_in() {
    let mut s = session();
    let domains = (0..1000)
        .map(|i| json!({"domain":format!("zone{i}.test"),"apiAccess":0}))
        .collect::<Vec<_>>();
    queue(
        &s,
        "domain/listAll",
        json!({"start":0,"sortName":"domain","sortDirection":"asc"}),
        json!({"status":"SUCCESS","domains":domains}),
    );
    queue(
        &s,
        "domain/listAll",
        json!({"start":1000,"sortName":"domain","sortDirection":"asc"}),
        json!({"status":"SUCCESS","domains":[{"domain":ZONE,"apiAccess":"1","notLocal":1}]}),
    );
    s.domains = s.list_domains().await.unwrap();
    assert_eq!(s.domains.len(), 1001);
    assert_eq!(s.domains[0].id, ZONE);
    assert!(s.domains[0].external);
    assert!(s
        .load("zone1.test")
        .await
        .unwrap_err()
        .contains("API Access"));
    assert!(s.selected.is_empty());
}
#[tokio::test]
async fn apex_wildcards_and_status_guard() {
    let mut s = session();
    queue(
        &s,
        "dns/retrieve/example.com",
        json!({}),
        json!({"status":"SUCCESS","records":[
            {"id":1,"name":"Example.com.","type":"TXT","ttl":"600","content":"k=v","prio":null,"notes":null},
            {"id":2,"name":"*.foo.example.com","type":"ALIAS","content":"example.net","ttl":900,"notes":"cdn"},
            {"id":3,"name":"_sip._tcp.example.com","type":"SRV","content":"5 5060 example.net","prio":"25","ttl":600},
            {"id":4,"name":ZONE,"type":"NS","content":"ns.example.net","ttl":600}
        ]}),
    );
    let rows = s.load(ZONE).await.unwrap();
    assert_eq!(rows[0].name, "@");
    assert_eq!(rows[1].name, "*.foo");
    assert_eq!(rows[1].remark, "cdn");
    assert_eq!(rows[2].mx, 25);
    assert!(rows[3].protected);
    assert!(s
        .apply(
            ZONE,
            Change::Status {
                id: "1".into(),
                enabled: false
            }
        )
        .await
        .unwrap_err()
        .contains("不支持"));
    assert!(s
        .apply(ZONE, Change::Remove { id: "4".into() })
        .await
        .is_err());
    assert!(s
        .apply("different.com", Change::Remove { id: "1".into() })
        .await
        .is_err());
    assert!(parse_record(
        &json!({"id":2,"name":"badexample.com","type":"TXT","content":"x","ttl":600}),
        ZONE
    )
    .is_err());
    assert!(parse_record(
        &json!({"id":"../2","name":ZONE,"type":"TXT","content":"x","ttl":600}),
        ZONE
    )
    .is_err());
}
#[tokio::test]
async fn create_uses_one_request_with_note_and_zero_priority() {
    let mut s = session();
    queue(
        &s,
        "dns/create/example.com",
        json!({"name":"","type":"MX","content":"mail.example.com","ttl":600,"prio":0,"notes":"邮件"}),
        json!({"status":"SUCCESS","id":42}),
    );
    s.apply(ZONE, Change::Create { form: draft() })
        .await
        .unwrap();
    assert!(s.selected.is_empty());
    assert!(s.mock.unwrap().into_inner().unwrap().is_empty());
}
#[tokio::test]
async fn edit_by_id_omits_unchanged_fields_and_preserves_zero() {
    let mut s = filled();
    let id = s.records[0].id.clone();
    assert_eq!(s.records[0].mx, 0);
    let mut form = draft();
    form.remark = "old".into();
    queue(
        &s,
        "dns/edit/example.com/9007199254740993",
        json!({"name":""}),
        json!({"status":"SUCCESS"}),
    );
    s.apply(
        ZONE,
        Change::Edit {
            id: id.clone(),
            form,
        },
    )
    .await
    .unwrap();
    let mut s = filled();
    queue(
        &s,
        "dns/edit/example.com/9007199254740993",
        json!({"notes":""}),
        json!({"status":"SUCCESS"}),
    );
    s.apply(
        ZONE,
        Change::Remark {
            id: id.clone(),
            remark: "".into(),
        },
    )
    .await
    .unwrap();
    let mut s = filled();
    queue(
        &s,
        "dns/delete/example.com/9007199254740993",
        json!({}),
        json!({"status":"SUCCESS","warnings":["external"]}),
    );
    assert!(s
        .apply(ZONE, Change::Remove { id })
        .await
        .unwrap()
        .is_some());
}
#[test]
fn international_zone_and_wildcard_records() {
    let zone = zone_name("示例.test").unwrap();
    let raw =
        json!({"name":"*.sub.示例.test.","type":"CNAME","content":"edge.test","id":9,"ttl":600});
    assert_eq!(parse_record(&raw, &zone).unwrap().name, "*.sub");
}
#[tokio::test]
async fn srv_priority_only_and_subdomain_delegation() {
    let mut s = session();
    let host = "_service._tcp";
    let id = "42";
    s.records.push(parse_record(&json!({"name":"_service._tcp.example.com","type":"SRV","id":42,"ttl":600,"content":"5 443 api.example.com","prio":10}),ZONE).unwrap());
    let form = Draft {
        name: host.into(),
        kind: "SRV".into(),
        mx: 0,
        remark: String::new(),
        value: "5 443 api.example.com".into(),
        ..draft()
    };
    queue(
        &s,
        "dns/edit/example.com/42",
        json!({"prio":0}),
        json!({"status":"SUCCESS"}),
    );
    s.apply(
        ZONE,
        Change::Edit {
            id: id.into(),
            form,
        },
    )
    .await
    .unwrap();
    let mut s = session();
    let mut form = Draft {
        kind: "NS".into(),
        value: "ns.example.net".into(),
        remark: String::new(),
        ..draft()
    };
    assert!(form.validate(Provider::Porkbun).is_err());
    form.name = "sub".into();
    queue(
        &s,
        "dns/create/example.com",
        json!({"name":"sub","type":"NS","content":"ns.example.net","ttl":600}),
        json!({"status":"SUCCESS","id":73}),
    );
    s.apply(ZONE, Change::Create { form }).await.unwrap();
}
#[tokio::test]
async fn no_cross_provider_or_implicit_fallback() {
    let mut s = session();
    assert!(s.post("Domain.List", json!({})).await.is_err());
    assert!(s.ali_call("DescribeDomains", json!({})).await.is_err());
    s.provider = Provider::Aliyun;
    assert!(s.pork_call("domain/listAll", json!({})).await.is_err());
}
