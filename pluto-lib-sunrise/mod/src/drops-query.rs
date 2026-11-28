fn component_tool_drops_query(
    tables: &BlockTables<'_>,
    stack: &ItemStack,
    state: sunrise_world::registry::BlockStateId,
) -> core::ops::ControlFlow<Option<bool>> {
    if tables.pack.assets.registry.state(state).is_none() {
        return core::ops::ControlFlow::Continue(());
    }
    let facts = tables.res.facts().get(state);
    let items = tables.res.items();
    match stack
        .data()
        .and_then(|data| data.other("minecraft:tool"))
        .and_then(|tool| {
            sunrise_world::pluto_tool_rules::evaluate_tool(tool, |spec| {
                items.block_matches(spec, &facts.name)
            })
        }) {
        Some(result) => core::ops::ControlFlow::Break(Some(result.correct_for_drops)),
        None => core::ops::ControlFlow::Continue(()),
    }
}
