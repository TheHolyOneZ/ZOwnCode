use tokio::sync::OnceCell;
use zbus::{Connection, MatchRule, MessageStream};

static SESSION: OnceCell<Connection> = OnceCell::const_new();

pub async fn session() -> zbus::Result<Connection> {
    SESSION.get_or_try_init(Connection::session).await.cloned()
}

pub async fn signals(
    conn: &Connection,
    interface: &str,
    path: &str,
    member: Option<&str>,
) -> zbus::Result<MessageStream> {
    let mut rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(interface)
        .path(path);
    if let Some(member) = member {
        rule = rule.member(member);
    }
    MessageStream::for_match_rule(rule.build()?, conn, std::num::NonZeroUsize::new(64)).await
}

pub async fn has_tray() -> bool {
    let ask = async {
        let conn = session().await?;
        let reply = conn
            .call_method(
                Some("org.kde.StatusNotifierWatcher"),
                "/StatusNotifierWatcher",
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &(
                    "org.kde.StatusNotifierWatcher",
                    "IsStatusNotifierHostRegistered",
                ),
            )
            .await?;
        let value: zbus::OwnedVariant = reply.body().deserialize()?;
        zbus::Result::Ok(bool::try_from(value).unwrap_or(false))
    };
    tokio::time::timeout(std::time::Duration::from_secs(3), ask)
        .await
        .is_ok_and(|r| r.unwrap_or(false))
}
