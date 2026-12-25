#![allow(clippy::unwrap_used)]

use dh_update::TrustList;

#[test]
fn the_trust_list_compiled_into_the_updater_is_one_the_updater_accepts() {
    let list = TrustList::parse(include_bytes!("../../../release/trust.json")).unwrap();
    assert!(!list.certs.is_empty());
}
