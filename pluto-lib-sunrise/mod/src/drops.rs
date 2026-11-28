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
            crate::pluto_tool_rules::evaluate_tool(tool, |spec| {
                // `Items::block_matches` inlined: it is private, and its body
                // is exactly this (`#tag` -> the pub tag table, else name equality).
                match spec.strip_prefix('#') {
                    Some(tag) => items.block_in_tag(tag, &facts.name),
                    None => spec == &*facts.name,
                }
            })
        })
        .map_or(value, |result| result.correct_for_drops)
}
