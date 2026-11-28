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
            crate::pluto_tool_rules::evaluate_tool(tool, |spec| {
                // `Items::block_matches` inlined: it is private, and its body
                // is exactly this (`#tag` -> the pub tag table, else name equality).
                match spec.strip_prefix('#') {
                    Some(tag) => items.block_in_tag(tag, &facts.name),
                    None => spec == &*facts.name,
                }
            })
        })
        .map_or(value, |result| result.speed)
}
