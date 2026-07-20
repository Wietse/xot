use ahash::{HashMap, HashMapExt};

use super::idmap::IdIndex;
use super::namespace::NamespaceId;

/// Id uniquely identifying a name and namespace.
#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq, Ord, PartialOrd)]
pub struct NameId(pub(crate) u16);

impl IdIndex<NameId> for NameId {
    fn to_id(index: usize) -> NameId {
        NameId(index as u16)
    }

    fn from_id(id: NameId) -> usize {
        id.0 as usize
    }
}

#[derive(Debug, Clone, Hash, PartialEq, Eq)]
pub(crate) struct Name {
    pub(crate) name: String,
    pub(crate) namespace_id: NamespaceId,
}

impl Name {
    pub(crate) fn new<S: Into<String>>(name: S, namespace_id: NamespaceId) -> Self {
        Self {
            name: name.into(),
            namespace_id,
        }
    }
}

/// Interning table for names.
///
/// Unlike the generic [`IdMap`](super::idmap::IdMap) this takes the name
/// string and namespace id separately, so a lookup hit does not need to
/// allocate an owned composite key — names are looked up once per element
/// open and close during parsing, making this a hot path.
#[derive(Debug, Clone)]
pub(crate) struct NameLookup {
    by_id: Vec<Name>,
    by_value: HashMap<NamespaceId, HashMap<String, NameId>>,
}

impl NameLookup {
    pub(crate) fn new() -> Self {
        NameLookup {
            by_id: Vec::new(),
            by_value: HashMap::new(),
        }
    }

    pub(crate) fn get_id_mut(&mut self, name: &str, namespace_id: NamespaceId) -> NameId {
        if let Some(id) = self.get_id(name, namespace_id) {
            return id;
        }
        let id = NameId::to_id(self.by_id.len());
        self.by_id.push(Name::new(name, namespace_id));
        self.by_value
            .entry(namespace_id)
            .or_default()
            .insert(name.to_string(), id);
        id
    }

    pub(crate) fn get_id(&self, name: &str, namespace_id: NamespaceId) -> Option<NameId> {
        self.by_value
            .get(&namespace_id)
            .and_then(|names| names.get(name))
            .copied()
    }

    #[inline]
    pub(crate) fn get_value(&self, id: NameId) -> &Name {
        &self.by_id[NameId::from_id(id)]
    }
}
