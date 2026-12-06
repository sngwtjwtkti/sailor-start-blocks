use sailor_operations::{studio::*,input::*,locale::*,release::*,webhooks::*,compatibility::*,Error};
use uuid::Uuid;
struct TestIdentity;
impl IdentityVerifier for TestIdentity {fn verify(&self,bearer:&str)->sailor_operations::Result<Uuid> {Uuid::parse_str(bearer).map_err(|_|Error::Denied)}}
fn actor()->Principal {Principal::authenticate(&TestIdentity,&Uuid::new_v4().to_string()).unwrap()}
fn workspace()->(Studio,Principal,String) {let mut studio=Studio::memory().unwrap();let owner=actor();let id=studio.create_workspace(&owner,"Test Studio").unwrap();(studio,owner,id)}

#[test]
fn ime_commits_once_and_deletes_complete_graphemes() {
    let mut input=TextInput::new(10);input.focus(true);input.preedit("にほん",Some((0,9))).unwrap();
    input.keyboard_text("に").unwrap();assert_eq!(input.text,"");input.commit("日本").unwrap();
    input.commit("👩‍💻").unwrap();input.backspace();assert_eq!(input.text,"日本");
}
#[test]
fn ime_rejects_cursor_inside_utf8_character() {let mut input=TextInput::new(10);input.focus(true);assert!(input.preedit("日",Some((1,2))).is_err());}
#[test]
fn keyboard_labels_come_from_the_os() {let mut labels=KeyLabels::default();assert_eq!(labels.label("KeyW"),None);labels.observe("KeyW","z");assert_eq!(labels.label("KeyW"),Some("z"));labels.invalidate();assert_eq!(labels.label("KeyW"),None);}
#[test]
fn cjk_composition_never_exceeds_the_committed_text_limit() {let mut input=TextInput::new(2);input.focus(true);input.commit("日本").unwrap();assert!(input.commit("語").is_err());assert_eq!(input.text,"日本");}
#[test]
fn regional_numbers_and_units_use_local_rules() {let german=LocaleRules::new("de-DE").unwrap();assert_eq!(german.number(123456,2).unwrap(),"1.234,56");let usa=LocaleRules::new("en-US").unwrap();assert_eq!(usa.distance(1609.344,None).unwrap(),"1.0 mi");}
#[test]
fn plural_categories_preserve_decimal_operands() {let rules=LocaleRules::new("ru-RU").unwrap();assert_eq!(format!("{:?}",rules.plural("2").unwrap()),"FEW");}
#[test]
fn layout_checks_use_shaped_bounds_and_mirror_twice() {let rect=Rect{x:10.,y:10.,width:40.,height:20.};assert!(!fits(rect,Rect{x:10.,y:10.,width:41.,height:20.}));assert_eq!(mirror(mirror(rect,100.),100.).x,rect.x);assert!(is_rtl("مرحبا"));}
#[test]
fn editors_cannot_manage_store_credentials_or_finance() {let(mut studio,owner,id)=workspace();let editor=actor();let invite=studio.invite(&owner,&id,editor.user(),Role::Editor,10,100).unwrap();studio.accept(&editor,&invite,11).unwrap();assert!(studio.authorize(&editor,&id,Capability::Edit).is_ok());assert!(studio.authorize(&editor,&id,Capability::ManageCredentials).is_err());assert!(studio.authorize(&editor,&id,Capability::ReadFinance).is_err());}
#[test]
fn playtesters_cannot_publish_or_edit() {let(mut studio,owner,id)=workspace();let tester=actor();let invite=studio.invite(&owner,&id,tester.user(),Role::Playtester,10,100).unwrap();studio.accept(&tester,&invite,11).unwrap();assert!(studio.authorize(&tester,&id,Capability::Playtest).is_ok());assert!(studio.authorize(&tester,&id,Capability::Publish).is_err());assert!(studio.authorize(&tester,&id,Capability::Edit).is_err());}
#[test]
fn finance_is_read_only_and_has_no_store_credentials() {let(mut studio,owner,id)=workspace();let finance=actor();let invite=studio.invite(&owner,&id,finance.user(),Role::FinanceReadOnly,10,100).unwrap();studio.accept(&finance,&invite,11).unwrap();assert!(studio.authorize(&finance,&id,Capability::ReadFinance).is_ok());assert!(studio.authorize(&finance,&id,Capability::ManageCredentials).is_err());assert!(studio.authorize(&finance,&id,Capability::Publish).is_err());}
#[test]
fn invitations_are_account_bound_expiring_and_single_use() {let(mut studio,owner,id)=workspace();let editor=actor();let other=actor();let invite=studio.invite(&owner,&id,editor.user(),Role::Editor,10,100).unwrap();assert!(studio.accept(&other,&invite,11).is_err());studio.accept(&editor,&invite,11).unwrap();assert!(studio.accept(&editor,&invite,12).is_err());let expired=studio.invite(&owner,&id,other.user(),Role::Editor,10,100).unwrap();assert!(studio.accept(&other,&expired,100).is_err());}
#[test]
fn owner_transfer_does_not_leave_two_owners() {let(mut studio,owner,id)=workspace();let editor=actor();let invite=studio.invite(&owner,&id,editor.user(),Role::Editor,10,100).unwrap();studio.accept(&editor,&invite,11).unwrap();studio.transfer_owner(&owner,&id,editor.user()).unwrap();assert_eq!(studio.role(&owner,&id).unwrap(),Role::Editor);assert_eq!(studio.role(&editor,&id).unwrap(),Role::Owner);assert!(studio.remove_member(&editor,&id,editor.user()).is_err());}
#[test]
fn outsiders_cannot_read_another_workspace() {let(studio,_,id)=workspace();assert!(studio.authorize(&actor(),&id,Capability::ReadFinance).is_err());}
fn ring()->(Studio,Principal,String,String,Principal,String) {let(mut studio,owner,id)=workspace();let tester=actor();let ring=studio.create_ring(&owner,&id,&RingSpec{game:"test-game".into(),build_hash:"a".repeat(64),kind:RingKind::PressEmbargo,opens:10,expires:100,embargo:50,watermark:true},10).unwrap();let key=studio.ring_invite(&owner,&id,&ring,tester.user(),90,10).unwrap();let session=studio.redeem_ring(&tester,&key,11).unwrap();(studio,owner,id,ring,tester,session)}
#[test]
fn private_ring_sessions_are_account_bound_and_expire() {let(studio,_,_,_,tester,session)=ring();assert!(studio.ring_access(&tester,&session,89).is_ok());assert!(studio.ring_access(&tester,&session,90).is_err());assert!(studio.ring_access(&actor(),&session,12).is_err());}
#[test]
fn private_builds_do_not_leak_into_public_discovery() {let(studio,owner,id,ring,_,_)=ring();assert!(studio.public_release(&ring,12).is_err());assert!(studio.promote_public(&owner,&id,&ring,49).is_err());studio.promote_public(&owner,&id,&ring,50).unwrap();assert!(studio.public_release(&ring,50).is_ok());}
#[test]
fn revoking_a_ring_blocks_existing_pack_sessions() {let(studio,owner,id,ring,tester,session)=ring();studio.revoke_ring(&owner,&id,&ring).unwrap();assert!(studio.ring_access(&tester,&session,12).is_err());}
#[test]
fn ring_feedback_is_scoped_and_watermark_changes_the_frame() {let(studio,owner,id,ring,tester,session)=ring();studio.submit_feedback(&tester,&session,"Camera clips near gate",12).unwrap();assert_eq!(studio.feedback(&owner,&id,&ring).unwrap(),vec!["Camera clips near gate"]);assert!(studio.feedback(&tester,&id,&ring).is_err());let tag=studio.ring_access(&tester,&session,12).unwrap().watermark_tag.unwrap();let mut frame=vec![50;64*64*4];let before=frame.clone();watermark_rgba(&mut frame,64,64,&tag).unwrap();assert_ne!(frame,before);}
#[test]
fn signatures_reject_tampering_and_old_timestamps() {let key=[8;32];let sig=signature(&key,10,"event-1",b"payload").unwrap();verify(&key,10,"event-1",b"payload",&sig,11).unwrap();assert!(verify(&key,10,"event-1",b"changed",&sig,11).is_err());assert!(verify(&key,10,"event-1",b"payload",&sig,311).is_err());}
#[test]
fn signed_outbox_is_durable_idempotent_and_lease_owned() {let(mut studio,owner,id)=workspace();studio.webhook_endpoint(&owner,&id,"https://example.org/events","secret-ref").unwrap();studio.emit(&owner,&id,"event-1",EventKind::GamePublished,&serde_json::json!({"game":"test"}),10).unwrap();studio.emit(&owner,&id,"event-1",EventKind::GamePublished,&serde_json::json!({"game":"test"}),10).unwrap();let delivery=studio.claim_delivery(10).unwrap().unwrap();assert!(studio.claim_delivery(10).unwrap().is_none());studio.complete_delivery(&delivery,Some(503),11).unwrap();assert!(studio.claim_delivery(15).unwrap().is_none());let retry=studio.claim_delivery(22).unwrap().unwrap();assert_eq!(retry.attempts,1);assert!(studio.complete_delivery(&delivery,Some(200),22).is_err());studio.complete_delivery(&retry,Some(200),22).unwrap();assert!(studio.claim_delivery(23).unwrap().is_none());}
#[test]
fn kernel_support_is_not_inferred_from_linux_or_deck() {let evidence=Evidence{runtime_tested:vec![Platform::Linux,Platform::SteamDeck],authoritative_server:true,replay_verifier:true};let kernel=Integrity::ClientKernel{vendor:"vendor".into(),certified:vec![Platform::Windows]};assert_eq!(assess(Platform::SteamDeck,&kernel,&evidence).support,Support::Unsupported);assert_eq!(assess(Platform::Linux,&Integrity::ServerAuthoritative,&evidence).support,Support::Supported);assert_eq!(assess(Platform::Proton,&Integrity::ServerAuthoritative,&evidence).support,Support::RequiresVerification);}
#[test]
fn unsigned_biometric_success_never_creates_an_action_proof() {let principal=actor();let mut keys=sailor_operations::passkeys::Passkeys::new("sailor.build","https://sailor.build").unwrap();assert!(keys.consume(&principal,"forged-proof",&sailor_operations::passkeys::HighTrustAction::LinkAccount{provider:"test".into()},10).is_err());}