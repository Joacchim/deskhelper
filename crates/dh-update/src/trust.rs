use serde::{Deserialize, Serialize};

use dh_ports::{Cert, PortResult, Thumbprint, TrustStore};

use crate::Error;

/// Every root deskhelper ever adds has a subject starting with this, and no other root is
/// ever removed.
pub const OUR_SUBJECT_PREFIX: &str = "CN=deskhelper release";

/// `trust.json`: the certificates the installed program trusts (D30).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustList {
    pub schema_version: u32,
    pub certs: Vec<Cert>,
}

impl TrustList {
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let list: Self = serde_json::from_slice(bytes).map_err(|e| Error::TrustList(e.to_string()))?;
        if list.schema_version != 1 {
            return Err(Error::TrustList(format!("schema_version {}", list.schema_version)));
        }
        if list.certs.is_empty() {
            return Err(Error::TrustList("no certificate".into()));
        }
        if let Some(c) = list.certs.iter().find(|c| !c.subject.starts_with(OUR_SUBJECT_PREFIX)) {
            return Err(Error::TrustList(format!("subject {} lacks {OUR_SUBJECT_PREFIX}", c.subject)));
        }
        Ok(list)
    }

    pub fn holds(&self, thumbprint: &Thumbprint) -> bool {
        self.certs.iter().any(|c| &c.thumbprint == thumbprint)
    }
}

/// What makes the Root store match the list.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SyncPlan {
    pub add: Vec<Cert>,
    pub remove: Vec<Thumbprint>,
}

impl SyncPlan {
    pub fn is_empty(&self) -> bool {
        self.add.is_empty() && self.remove.is_empty()
    }
}

/// Adds every listed certificate missing from the store, and removes every one of our roots
/// the list no longer holds. Roots of other publishers are never in the plan.
pub fn trust_sync(list: &TrustList, store: &dyn TrustStore) -> PortResult<SyncPlan> {
    let roots = store.roots()?;
    let add = list.certs.iter().filter(|c| !roots.iter().any(|r| r.thumbprint == c.thumbprint)).cloned().collect();
    let remove = roots
        .into_iter()
        .filter(|r| r.subject.starts_with(OUR_SUBJECT_PREFIX) && !list.holds(&r.thumbprint))
        .map(|r| r.thumbprint)
        .collect();
    Ok(SyncPlan { add, remove })
}

/// Adds before removing, so the store never lacks the certificate the program is signed with.
pub fn apply_sync(plan: &SyncPlan, store: &mut dyn TrustStore) -> PortResult<()> {
    for cert in &plan.add {
        store.add_root(cert)?;
    }
    for thumbprint in &plan.remove {
        store.remove_root(thumbprint)?;
    }
    Ok(())
}

/// Removes every root deskhelper added, at uninstall.
pub fn remove_all_ours(store: &mut dyn TrustStore) -> PortResult<usize> {
    let ours: Vec<_> = store
        .roots()?
        .into_iter()
        .filter(|r| r.subject.starts_with(OUR_SUBJECT_PREFIX))
        .map(|r| r.thumbprint)
        .collect();
    for thumbprint in &ours {
        store.remove_root(thumbprint)?;
    }
    Ok(ours.len())
}
