//! MCP 集成测试：服务器和客户端在同一进程里用内存管道对话（和 stdio 同一套协议；不起子进程，免得依赖构建产物的位置），调 create、connect、board_summary（place 先把两张卡放上白板）。
//! 检查：结果里有卡和关系；库里这些操作的 actor 是 mcp（所以进了操作日志、能撤销）。

use std::{fs, sync::Arc};

use kb_bridge::Link;
use kb_domain::Actor;
use kb_mcp::Server;
use rmcp::{
    model::{CallToolRequestParams, CallToolResult, ContentBlock},
    service::serve_client,
    ServiceExt,
};
use serde_json::{json, Value};

fn text(r: &CallToolResult) -> String {
    match &r.content[0] {
        ContentBlock::Text(t) => t.text.clone(),
        other => panic!("不是文字：{other:?}"),
    }
}

#[tokio::test]
async fn create_connect_summary() {
    let dir = std::env::temp_dir().join(format!("kb-mcp-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    // 没有程序开着这个库：第一次调用时 kb-mcp 自己开库（不开管道，测试里不需要别人转发进来）。
    let link = Arc::new(Link::new(&dir, false, |_| {}).unwrap());
    let server = Server::new(link.clone(), None).unwrap();
    let (to_server, to_client) = tokio::io::duplex(1 << 16);
    tokio::spawn(async move { server.serve(to_server).await.unwrap().waiting().await });
    let client = serve_client((), to_client).await.unwrap();

    let names: Vec<String> = client.list_all_tools().await.unwrap().into_iter().map(|t| t.name.to_string()).collect();
    for want in ["create", "connect", "place", "board_summary"] {
        assert!(names.iter().any(|n| n == want), "缺工具 {want}：{names:?}");
    }

    let call = async |name: &str, args: Value| {
        let r = client.call_tool(CallToolRequestParams::new(name.to_string()).with_arguments(args.as_object().unwrap().clone())).await.unwrap();
        assert_ne!(r.is_error, Some(true), "{name} 失败：{}", text(&r));
        text(&r)
    };
    call("create", json!({ "title": "甲", "body": "第一张" })).await;
    call("create", json!({ "title": "乙", "body": "第二张" })).await;
    call("place", json!({ "node": "甲", "region": "板", "new": true, "pos": [0.0, 0.0] })).await;
    call("place", json!({ "node": "乙", "region": "板", "new": true, "pos": [200.0, 0.0] })).await;
    call("connect", json!({ "from": "乙", "to": "甲", "type": "supports" })).await;
    let summary = call("board_summary", json!({ "region": "板" })).await;
    assert!(summary.contains("「甲」") && summary.contains("「乙」"), "{summary}");
    assert!(summary.contains("--supports-->"), "{summary}");

    // 出错也是工具结果，不是协议错误。
    let bad = client.call_tool(CallToolRequestParams::new("connect".to_string())).await.unwrap();
    assert_eq!(bad.is_error, Some(true));
    client.cancel().await.unwrap();

    // 库里：每个写入操作的 actor 都是 mcp。
    let own = link.local().unwrap().expect("kb-mcp 自己开着库");
    let ops = kb_domain::Store::ops_after(&*own.vault, 0).unwrap();
    assert!(!ops.is_empty() && ops.iter().all(|o| o.op.actor == Actor::Mcp));
}
