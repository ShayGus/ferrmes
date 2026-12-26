//! Compare generated calls to a real httpx client. The permanent suite reads
//! the saved answers and never needs Python.

use proptest::prelude::*;
use serde_json::{Value, json};

use super::run;
use crate::testing::{Oracle, compare_generated};

fn response() -> impl Strategy<Value = Value> {
    let unusual = prop::sample::select(vec![
        "NaN",
        "Infinity",
        "-Infinity",
        "1e999",
        "-1e-999",
        "-0.0",
        "9223372036854775808",
        "18446744073709551616",
        r#""\ud800""#,
        r#""\udfff""#,
        r#""\ud83d\ude00""#,
    ])
    .prop_map(str::to_owned);
    let text = any::<String>().prop_map(|value| json!(value).to_string());
    let number = (any::<i64>(), -315i16..=315).prop_map(|(n, k)| format!("{n}e{k}"));
    prop::collection::vec(prop_oneof![text,number,unusual],0..9).prop_map(|values|{
        let body=format!(" [ {} ]\n",values.join(", "));
        let reply=format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",body.len());
        json!({"name":"generated JSON","server":[{"text":reply}],"steps":[{"url":"http://one.test:$SERVER/json"}]})
    })
}

fn upload() -> impl Strategy<Value = Value> {
    (".{1,15}",".{1,24}",".{0,40}","[a-z_]{1,8}",".{0,30}").prop_map(|(name,file,text,key,value)|{
        let target="http://one.test:$SERVER/send";
        let form=json!([[key,value]]);
        json!({"name":"generated form and multipart","steps":[
            {"method":"POST","url":target,"form":form},
            {"method":"POST","url":target,"form":form,"upload":[{"name":name,"file":file,"type":"text/plain","text":text}]}
        ]})
    })
}

#[test]
#[ignore = "uses test-kit/venv with the pinned httpx"]
fn generated_calls_match_httpx() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let oracle = Oracle::start("httpx_oracle.py", &["serve"]);
    compare_generated(prop_oneof![response(), upload()], oracle, |case| {
        runtime.block_on(run(serde_json::from_value(case.clone()).unwrap()))
    });
}
