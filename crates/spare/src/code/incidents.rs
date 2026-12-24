//! `cron.incidents` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.incidents:set_incident_state`
fn set_incident_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let incident_id = locals.take("incident_id");
        let state = locals.take("state");
        if !contains(
            world,
            &world.look_up("cron.incidents:INCIDENT_STATES").await?,
            &state,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let now = world
            .call(
                &call(world, "cron.incidents:_hermes_now", Args::default()).await?,
                "isoformat",
                Args::default(),
            )
            .await?;
        let scope_1 = call(world, "cron.incidents:_transaction", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT state FROM cron_incidents WHERE id=?"), Val::tuple([incident_id.clone()])])).await?, "fetchone", Args::default()).await?;
if row.is_none() || (equal(world, &item(world, &row, &text("state")).await?, &text("closed")).await?) {
return Ok(Flow::Return(Val::Bool(false)));
}
if equal(world, &state, &text("alerted")).await? {
world.call(&conn, "execute", Args::new([text("UPDATE cron_incidents SET state='alerted', alerted_at=? WHERE id=?"), Val::tuple([now.clone(), incident_id.clone()])])).await?;
return Ok(Flow::Return(Val::Bool(true)));
}
if equal(world, &item(world, &row, &text("state")).await?, &state).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
if equal(world, &state, &text("closed")).await? {
world.call(&conn, "execute", Args::new([text("UPDATE cron_incidents\n                   SET state='closed', closed_at=?, acked_at=?\n                   WHERE id=? AND state != 'closed'"), Val::tuple([now.clone(), now.clone(), incident_id.clone()])])).await?;
}
else {
world.call(&conn, "execute", Args::new([text("UPDATE cron_incidents SET state=? WHERE id=?"), Val::tuple([state.clone(), incident_id.clone()])])).await?;
}
return Ok(Flow::Return(Val::Bool(true)));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.incidents:ack_incident`
fn ack_incident(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let incident_id = locals.take("incident_id");
        call(
            world,
            "cron.incidents:set_incident_state",
            Args::new([incident_id.clone(), text("closed")]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.incidents:set_incident_state", set_incident_state),
    code!("cron.incidents:ack_incident", ack_incident),
];
