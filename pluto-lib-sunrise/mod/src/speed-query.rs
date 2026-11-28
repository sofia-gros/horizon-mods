fn component_tool_speed_query(
    value: Option<f32>,
    game: &Game<'_>,
    level: LevelRef,
    pos: [i32; 3],
    tool: Option<&ItemStack>,
) -> Option<f32> {
    let host = value?;
    let world = game.native_level_read_world(level)?;
    let state = world.block(pos[0], pos[1], pos[2]);
    let facts = game.res.facts().get(state);
    let items = game.items();
    Some(
        tool.and_then(|stack| {
            let tool = stack.data()?.other("minecraft:tool")?;
            sunrise_world::pluto_tool_rules::evaluate_tool(tool, |spec| {
                items.block_matches(spec, &facts.name)
            })
        })
        .map_or(host, |result| result.speed),
    )
}
