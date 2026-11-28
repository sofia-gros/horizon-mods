fn component_tool_drops_query(
    value: Option<bool>,
    tables: &BlockTables<'_>,
    stack: &ItemStack,
    state: sunrise_world::registry::BlockStateId,
) -> Option<bool> {
    let host = value?;
    let facts = tables.res.facts().get(state);
    let items = tables.res.items();
    Some(
        stack
            .data()
            .and_then(|data| data.other("minecraft:tool"))
            .and_then(|tool| {
                sunrise_world::pluto_tool_rules::evaluate_tool(tool, |spec| {
                    items.block_matches(spec, &facts.name)
                })
            })
            .map_or(host, |result| result.correct_for_drops),
    )
}
