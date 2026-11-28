fn component_tool_speed_query(
    game: &Game<'_>,
    level: LevelRef,
    pos: [i32; 3],
    tool: Option<&ItemStack>,
) -> core::ops::ControlFlow<Option<f32>> {
    let Some(world) = game.native_level_read_world(level) else {
        return core::ops::ControlFlow::Continue(());
    };
    if !world.loaded(pos[0], pos[2]) || !world.shape.contains_y(pos[1]) {
        return core::ops::ControlFlow::Continue(());
    }
    let state = world.block(pos[0], pos[1], pos[2]);
    let facts = game.res.facts().get(state);
    let items = game.items();
    match tool.and_then(|stack| {
        let tool = stack.data()?.other("minecraft:tool")?;
        sunrise_world::pluto_tool_rules::evaluate_tool(tool, |spec| {
            items.block_matches(spec, &facts.name)
        })
    }) {
        Some(result) => core::ops::ControlFlow::Break(Some(result.speed)),
        None => core::ops::ControlFlow::Continue(()),
    }
}
