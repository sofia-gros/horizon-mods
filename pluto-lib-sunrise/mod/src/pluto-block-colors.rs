// PlutoLib's render-thread bridge. The caller supplies its actual asset registry,
// so numeric state ids are never decoded against a stale global registry.
use std::collections::BTreeMap;
use std::sync::OnceLock;
use sunrise_world::registry::{BlockRegistry, BlockStateId};

type Query = fn(&str, &BTreeMap<String, String>, Option<[i32; 3]>, i32) -> Option<u32>;
#[derive(Clone, Copy)]
struct Provider {
    has: fn(&str) -> bool,
    query: Query,
}
static PROVIDER: OnceLock<Provider> = OnceLock::new();

pub fn set_provider(has: fn(&str) -> bool, query: Query) {
    let _ = PROVIDER.set(Provider { has, query });
}

/// The installed provider, installing the pure colour registry on first
/// use: in the split build no registration pass runs in the game crate
/// to call `set_provider` (the old single-crate pass did), so the woven
/// module reaches the registry in the mod crate directly, as the other
/// woven access modules reach `pluto_lib::pluto_api`.
fn provider() -> Option<&'static Provider> {
    if let Some(provider) = PROVIDER.get() {
        return Some(provider);
    }
    let _ = PROVIDER.set(Provider {
        has: pluto_lib::pure::color_provider_api_v1::has_block_provider,
        query: pluto_lib::pure::color_provider_api_v1::block_color_from_host,
    });
    PROVIDER.get()
}

pub fn color_in(
    registry: &BlockRegistry,
    id: BlockStateId,
    pos: Option<[i32; 3]>,
    tint_index: i32,
) -> Option<u32> {
    if tint_index < 0 {
        return None;
    }
    let provider = provider()?;
    let state = registry.state(id)?;
    if !(provider.has)(&state.name) {
        return None;
    }
    let properties = state
        .properties
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    (provider.query)(&state.name, &properties, pos, tint_index).map(|color| color & 0xFF_FFFF)
}
