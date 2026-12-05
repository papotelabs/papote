//! The person's control as a table: the person, the owning conversation and another one,
//! against each share and a take-over.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

use super::*;

fn conversation(n: u8) -> ConversationId {
    ConversationId::parse(&format!("c_000000000000000000000000{n:02}")).unwrap()
}

fn agent(n: u8) -> Caller {
    Caller::Agent {
        conversation: conversation(n),
    }
}

fn agents_session() -> Owner {
    Owner::Agent {
        conversation: conversation(1),
    }
}

const ALL: [Op; 4] = [Op::Read, Op::Write, Op::Resize, Op::Close];

#[test]
fn the_person_may_do_everything_whatever_the_share_or_a_take_over() {
    for owner in [Owner::Person, agents_session()] {
        for op in ALL {
            assert_eq!(rule(&owner, Share::None, true, &Caller::Person, op), Ok(()));
        }
    }
}

#[test]
fn the_owning_conversation_may_do_everything_but_type_resize_or_close_while_held() {
    let owner = agents_session();
    for op in ALL {
        assert_eq!(rule(&owner, Share::None, false, &agent(1), op), Ok(()));
    }
    assert_eq!(rule(&owner, Share::None, true, &agent(1), Op::Read), Ok(()));
    for op in [Op::Write, Op::Resize, Op::Close] {
        assert_eq!(
            rule(&owner, Share::None, true, &agent(1), op),
            Err(AccessError::Held)
        );
    }
}

#[test]
fn another_conversation_needs_the_share_and_never_closes() {
    for owner in [Owner::Person, agents_session()] {
        let other = agent(2);
        let none = |op| rule(&owner, Share::None, false, &other, op);
        assert_eq!(none(Op::Read), Err(AccessError::NotShared));
        assert_eq!(none(Op::Write), Err(AccessError::NotShared));
        assert_eq!(none(Op::Close), Err(AccessError::NotShared));

        let read = |op| rule(&owner, Share::Read, false, &other, op);
        assert_eq!(read(Op::Read), Ok(()));
        assert_eq!(read(Op::Write), Err(AccessError::ReadOnly));
        assert_eq!(read(Op::Resize), Err(AccessError::ReadOnly));
        assert_eq!(read(Op::Close), Err(AccessError::NotOwner));

        let write = |op, held| rule(&owner, Share::ReadWrite, held, &other, op);
        assert_eq!(write(Op::Write, false), Ok(()));
        assert_eq!(write(Op::Resize, false), Ok(()));
        assert_eq!(write(Op::Close, false), Err(AccessError::NotOwner));
        assert_eq!(write(Op::Write, true), Err(AccessError::Held));
        assert_eq!(write(Op::Read, true), Ok(()), "reading works while held");
    }
}

#[test]
fn access_is_what_list_sessions_reports() {
    let owner = agents_session();
    assert_eq!(access(&owner, Share::None, &Caller::Person), Access::Owner);
    assert_eq!(access(&owner, Share::None, &agent(1)), Access::Owner);
    assert_eq!(access(&owner, Share::None, &agent(2)), Access::None);
    assert_eq!(access(&owner, Share::Read, &agent(2)), Access::Read);
    assert_eq!(
        access(&Owner::Person, Share::ReadWrite, &agent(2)),
        Access::ReadWrite
    );
}

#[test]
fn a_new_session_starts_shared_as_the_setting_says_for_the_person_only() {
    assert_eq!(Share::starting(&Owner::Person, Share::Read), Share::Read);
    assert_eq!(Share::starting(&Owner::Person, Share::None), Share::None);
    assert_eq!(
        Share::starting(&Owner::Person, Share::ReadWrite),
        Share::Read,
        "the setting offers none or read"
    );
    assert_eq!(Share::starting(&agents_session(), Share::Read), Share::None);
}

#[test]
fn shares_serialize_as_camel_case() {
    let names: Vec<_> = [Share::None, Share::Read, Share::ReadWrite]
        .iter()
        .map(|s| serde_json::to_value(s).unwrap())
        .collect();
    assert_eq!(names, ["none", "read", "readWrite"]);
}

#[test]
fn person_typed_is_told_once_to_each_conversation() {
    let mut rules = Rules::new(Share::None);
    let now = Instant::now();
    assert!(!rules.take_person_typed(&conversation(1)));
    rules.wrote(&agent(1), now);
    assert!(!rules.take_person_typed(&conversation(1)), "its own writes");
    rules.wrote(&Caller::Person, now);
    assert!(rules.take_person_typed(&conversation(1)));
    assert!(!rules.take_person_typed(&conversation(1)), "told once");
    assert!(
        rules.take_person_typed(&conversation(2)),
        "a conversation that never asked is told of what the person typed before"
    );
}

#[test]
fn the_last_writer_is_typing_for_five_seconds() {
    let mut rules = Rules::new(Share::None);
    let at = Instant::now();
    assert_eq!(rules.typing(at), None);
    rules.wrote(&agent(1), at);
    assert_eq!(rules.typing(at + Duration::from_secs(4)), Some(agent(1)));
    assert_eq!(rules.typing(at + TYPING_SHOWN), None);
    rules.wrote(&Caller::Person, at + Duration::from_secs(6));
    assert_eq!(
        rules.typing(at + Duration::from_secs(7)),
        Some(Caller::Person)
    );
}
