fn component_tool_speed(
    value: f32,
    game: &Game<'_>,
    state: sunrise_world::registry::BlockStateId,
) -> f32 {
    let facts = game.res.facts().get(state);
    let items = game.items();
    game.held()
        .and_then(|stack| {
            let tool = stack.data()?.other("minecraft:tool")?;
            sunrise_world::pluto_tool_rules::evaluate_tool(tool, |spec| {
                items.block_matches(spec, &facts.name)
            })
        })
        .map_or(value, |result| result.speed)
}
