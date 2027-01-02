//! Section 4.6: who may answer a question, and what the device hears.

use serde_json::{Value, json};

use super::*;

fn answer(session: &str, choice: u64) -> Value {
    json!({ "t": "session.answer", "id": 7, "sessionId": session, "question": "q7Xk2mR9tB4w", "choice": choice })
}

#[tokio::test]
async fn an_owner_answers_from_the_list() {
    let gw = Gateway::start().await;
    let host = FakeHost::start("SESSIONAAAAA").await;
    gw.share(&host, "SESSIONAAAAA", true, false);
    gw.share(&host, "SESSIONBBBBB", false, false);
    let (mut device, id, token) = gw.pair("owner").await;
    device
        .request(json!({ "t": "sessions.watch", "id": 1 }))
        .await;

    let reply = device.request(answer("SESSIONAAAAA", 2)).await;
    assert_eq!(
        reply,
        json!({ "t": "session.answered", "id": 7, "sessionId": "SESSIONAAAAA" })
    );
    assert_eq!(
        *host.queries.lock().unwrap(),
        ["&answer=q7Xk2mR9tB4w&choice=2"]
    );

    *host.says.lock().unwrap() = Says::Stale;
    let reply = device.request(answer("SESSIONAAAAA", 0)).await;
    assert_eq!(reply["code"], "stale");
    assert_eq!(reply["id"], 7);

    // Not shared, unknown, and a host from before answers.
    let asked = host.queries.lock().unwrap().len();
    for session in ["SESSIONBBBBB", "SESSIONCCCCC"] {
        let reply = device.request(answer(session, 0)).await;
        assert_eq!(reply["code"], "not_found");
    }
    assert_eq!(host.queries.lock().unwrap().len(), asked);
    *host.says.lock().unwrap() = Says::Old;
    let reply = device.request(answer("SESSIONAAAAA", 0)).await;
    assert_eq!(reply["code"], "not_found");

    // The channel still works, and still opens a session.
    device.ping().await;
    device.open("SESSIONAAAAA").await;
    device.send(answer("SESSIONAAAAA", 0)).await;
    let reply = device.recv_until(|m| m["t"] == "error").await;
    assert_eq!(reply["code"], "bad_request");

    // The host took the answer and went away: nobody knows, so nothing is said.
    *host.says.lock().unwrap() = Says::Nothing;
    let mut device = gw.auth(&id, &token).await;
    device.send(answer("SESSIONAAAAA", 0)).await;
    assert_eq!(device.closed().await, 4008);
    gw.stop().await;
}

#[tokio::test]
async fn a_viewer_never_answers() {
    let gw = Gateway::start().await;
    let host = FakeHost::start("SESSIONAAAAA").await;
    gw.share(&host, "SESSIONAAAAA", true, false);
    for guest in [false, true] {
        gw.set_share("SESSIONAAAAA", true, guest);
        let (mut device, _, _) = gw.pair("viewer").await;
        let reply = device.request(answer("SESSIONAAAAA", 0)).await;
        assert_eq!(reply["code"], "forbidden", "guest typing: {guest}");
    }
    assert!(host.queries.lock().unwrap().is_empty());
    gw.stop().await;
}
