fn pluto_movement_table(
    value: Result<MotionResources>,
    assets: &Assets,
) -> Result<MotionResources> {
    let mut value = value;
    if let Ok(resources) = &mut value {
        sunrise_world::movement_properties::pluto_movement::apply_bound(
            &mut resources.blocks,
            assets.registry,
        );
    }
    value
}
