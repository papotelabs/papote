use super::*;

fn account(id: &str, provider: &str, key: &str, subject: &str) -> Account {
    Account {
        id: AccountId::parse(id).unwrap(),
        provider: ProviderId::parse(provider).unwrap(),
        key: AccountKey::parse(key).unwrap(),
        label: key.to_owned(),
        subject: subject.into(),
        scopes: vec!["openid".into(), "https://x.example/read".into()],
        scopes_wanted: vec!["Mail.Send".into()],
        status: AccountStatus::MissingScopes,
        status_words: Some("Google did not grant: gmail.send".into()),
        expires_at: Some(Timestamp(1_000)),
        connected_at: Timestamp(500),
        refreshed_at: None,
        client: ClientRef::Own,
    }
}

const A: &str = "ac_01JD3X9A2K0000000000000001";
const B: &str = "ac_01JD3X9A2K0000000000000002";

#[tokio::test]
async fn an_account_round_trips_and_is_replaced_whole() {
    let store = SqliteStore::open_in_memory().unwrap();
    let id = AccountId::parse(A).unwrap();
    assert_eq!(store.account(&id).await.unwrap(), None);
    let mut a = account(A, "google", "me@gmail.com", "sub-1");
    store.put_account(&a).await.unwrap();
    assert_eq!(store.account(&id).await.unwrap(), Some(a.clone()));
    a.status = AccountStatus::Ready;
    a.status_words = None;
    a.refreshed_at = Some(Timestamp(2_000));
    a.client = ClientRef::Shipped;
    store.put_account(&a).await.unwrap();
    assert_eq!(store.accounts().await.unwrap(), [a]);
    store.remove_account(&id).await.unwrap();
    store.remove_account(&id).await.unwrap();
    assert!(store.accounts().await.unwrap().is_empty());
}

#[tokio::test]
async fn one_account_per_provider_and_key_or_subject() {
    let store = SqliteStore::open_in_memory().unwrap();
    store
        .put_account(&account(A, "google", "me@gmail.com", "sub-1"))
        .await
        .unwrap();
    let same_key = account(B, "google", "me@gmail.com", "sub-2");
    assert!(store.put_account(&same_key).await.is_err());
    let same_subject = account(B, "google", "other@gmail.com", "sub-1");
    assert!(store.put_account(&same_subject).await.is_err());
    let other_provider = account(B, "microsoft", "me@gmail.com", "sub-1");
    store.put_account(&other_provider).await.unwrap();
    let listed: Vec<String> = store
        .accounts()
        .await
        .unwrap()
        .iter()
        .map(|a| a.target())
        .collect();
    assert_eq!(listed, ["google/me@gmail.com", "microsoft/me@gmail.com"]);
}

#[tokio::test]
async fn the_persons_own_clients_are_kept_per_provider() {
    let store = SqliteStore::open_in_memory().unwrap();
    assert!(store.own_clients().await.unwrap().is_empty());
    let google = ProviderId::parse("google").unwrap();
    let mut client = OwnClient {
        provider: google.clone(),
        client_id: "123.apps.googleusercontent.com".into(),
        has_secret: false,
    };
    store.put_own_client(&client).await.unwrap();
    client.has_secret = true;
    store.put_own_client(&client).await.unwrap();
    assert_eq!(store.own_clients().await.unwrap(), [client]);
    store.remove_own_client(&google).await.unwrap();
    store.remove_own_client(&google).await.unwrap();
    assert!(store.own_clients().await.unwrap().is_empty());
}
