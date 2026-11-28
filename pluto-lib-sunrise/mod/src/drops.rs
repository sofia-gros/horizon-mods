fn component_tool_drops(
    value: bool,
    game: &Game<'_>,
    state: sunrise_world::registry::BlockStateId,
) -> bool {
    let facts = game.res.facts().get(state);
    if !facts.requires_tool {
        return value;
    }
    let items = game.items();
    game.stack_in(game.selected)
        .and_then(|stack| {
            let tool = stack.data()?.other("minecraft:tool")?;
            sunrise_world::pluto_tool_rules::evaluate_tool(tool, |spec| {
                items.block_matches(spec, &facts.name)
            })
        })
        .map_or(value, |result| result.correct_for_drops)
}
