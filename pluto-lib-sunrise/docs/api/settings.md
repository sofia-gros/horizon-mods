# Settings

PlutoLib extra (Fabric API has none; NeoForge keeps the same shape in `ModConfigSpec`). A mod declares typed settings while it sets up; the game keeps the values and draws them on the mod's own page in Options > Mods, so the player flips them there and the mod just reads the current value back through the handle it was given. PlutoLib stores nothing and no file appears — the right shape for per-player presentation preferences. For settings that live in a text file instead, see [config](config.md).

Declare inside your mod's register phase, and keep the handles.

## Basic Example

Declare two toggles, then read them wherever the thing they control is drawn:

```rust
use pluto_lib::{Setting, Settings};
use std::sync::OnceLock;

static SHOW_ITEMS: OnceLock<Setting<bool>> = OnceLock::new();

let settings = Settings::new("example");
SHOW_ITEMS.set(settings.register_bool("show_transit_items", true).done()).unwrap();

let visible = settings.get(SHOW_ITEMS.get().unwrap());
assert!(visible, "the declared default, before the player changes it");
```

The row's label is the translation key `example.setting.show_transit_items` unless the declaration overrides it. A mod with at least one declared setting lights the Config button on its Mods page.

## The Four Kinds

A toggle is a `bool`, a choice an index into its options, a range an `f64` the slider stops along, a colour a `u32` (`0xRRGGBB`, no alpha):

```rust
use pluto_lib::Settings;

let settings = Settings::new("example");
let volume = settings.register_range("volume", 0.0..=1.0, 0.25, 0.5).done();
let mode = settings.register_choice("mode", &["example.mode.slow", "example.mode.fast"], 0).done();
let tint = settings.register_color("tint", 0x33_66CC).done();
assert_eq!(settings.get(&volume), 0.5);
assert_eq!(settings.get(&mode), 0);
assert_eq!(settings.get(&tint), 0x33_66CC);
```

Labels and tooltips are translation keys; override them on the builder when the conventional key does not fit:

```rust
use pluto_lib::Settings;

let settings = Settings::new("example");
let speed = settings
    .register_range("speed", 0.5..=4.0, 0.5, 1.0)
    .label("example.speed")
    .tooltip("example.speed.about")
    .done();
assert_eq!(speed.key(), "speed");
```

## Hearing a Change

`SettingsEvents::CHANGED` fires the moment a value moves — the player flipped it, a mod wrote it, the game reloaded — so derived state can be dropped at once instead of re-read every frame:

```rust
use pluto_lib::{SettingValue, SettingsEvents};
use std::sync::atomic::{AtomicBool, Ordering};

static DIRTY: AtomicBool = AtomicBool::new(false);
SettingsEvents::CHANGED.register(|change| {
    if change.mod_id == "example" && change.value == SettingValue::Toggle(false) {
        DIRTY.store(true, Ordering::Relaxed);
    }
});
```

Every mod hears every change, so check `change.mod_id` first, as with config files.

## Writing a Value

A mod can write its own setting (a first-run default, a reset button). The write lands at once and the game is told at the next moment it lends a host:

```rust
use pluto_lib::Settings;

let settings = Settings::new("example");
let on = settings.register_bool("on", true).done();
assert!(settings.set(&on, false));
assert!(!settings.get(&on));
```

A write of another mod's handle, an undeclared handle, or a value outside the setting's bounds is refused and changes nothing.

## Your Own Screen

When rows and sliders do not fit, give the mod its own config screen instead: the game calls the factory when Config is pressed for the mod, and a `true` answer opens the mod's screen (drawn through the screen API) over the Mods screen:

```rust
use pluto_lib::Settings;

let settings = Settings::new("example");
settings.register_screen(|ctx| ctx.mod_id == "example");
```

Declared settings stay the default choice; a screen is the escape hatch, not the starting point.

## Reference

### `Settings`

![Horizon: inert](badges/horizon-inert.svg) ![Sunrise: works](badges/sunrise-works.svg)

A mod's settings facade: declare through it in the register phase, read and write through it anywhere.

> Cheap to make — `Settings::new("pipes")` is the whole setup. Every handle it hands out
> and every read or write through it stays inside that mod's own settings; the facade is
> the owner binding, so no call can name another mod's setting.

```rust
use pluto_lib::Settings;

let settings = Settings::new("example");
assert_eq!(settings.mod_id(), "example");
```

### `Settings::register_bool`

![Horizon: inert](badges/horizon-inert.svg) ![Sunrise: works](badges/sunrise-works.svg)

Declares an on/off setting, `default` before the player changes it.

`fn register_bool(&self, key: &str, default: bool) -> SettingBuilder<bool>`

> The common case is one line: the label defaults to `<mod_id>.setting.<key>`. Finish the
> declaration with `SettingBuilder::done` to get the handle.

```rust
use pluto_lib::Settings;

let settings = Settings::new("example");
let show = settings.register_bool("show_widgets", true).done();
assert!(settings.get(&show));
```

### `Settings::register_choice`

![Horizon: inert](badges/horizon-inert.svg) ![Sunrise: works](badges/sunrise-works.svg)

Declares a setting that is one of `options` (translation keys, in the order the button cycles through them), picked by index.

`fn register_choice(&self, key: &str, options: &[&str], default: usize) -> SettingBuilder<usize>`

> The value is the index, so adding an option at the end later keeps saved picks meaning
> what they meant. `default` must be one of the options, as `SettingSpec::check` reports.

```rust
use pluto_lib::Settings;

let settings = Settings::new("example");
let mode = settings.register_choice("mode", &["example.mode.a", "example.mode.b"], 1).done();
assert_eq!(settings.get(&mode), 1);
```

### `Settings::register_range`

![Horizon: inert](badges/horizon-inert.svg) ![Sunrise: works](badges/sunrise-works.svg)

Declares a number setting drawn as a slider over `range`, stopping every `step`.

`fn register_range(&self, key: &str, range: RangeInclusive<f64>, step: f64, default: f64) -> SettingBuilder<f64>`

> `default` sits inside the range and `step` fits in it; a spec that cannot work is
> refused by the game, and `SettingSpec::check` names the reason beforehand.

```rust
use pluto_lib::Settings;

let settings = Settings::new("example");
let speed = settings.register_range("speed", 0.5..=4.0, 0.5, 1.5).done();
assert_eq!(settings.get(&speed), 1.5);
```

### `Settings::register_color`

![Horizon: inert](badges/horizon-inert.svg) ![Sunrise: works](badges/sunrise-works.svg)

Declares a colour setting, `0xRRGGBB` without alpha.

`fn register_color(&self, key: &str, default: u32) -> SettingBuilder<u32>`

> The colour is the whole value; there is no alpha channel, and a default with bits above
> `0xFF_FFFF` is refused, as `SettingSpec::check` reports.

```rust
use pluto_lib::Settings;

let settings = Settings::new("example");
let tint = settings.register_color("tint", 0x33_66CC).done();
assert_eq!(settings.get(&tint), 0x33_66CC);
```

### `Settings::get`

![Horizon: inert](badges/horizon-inert.svg) ![Sunrise: works](badges/sunrise-works.svg)

The setting's current value: the game's, as the bridge mirrors it, or the declared default before the bridge has reported one.

`fn get<T: SettingValueOf>(&self, setting: &Setting<T>) -> T`

> Reads are plain value reads, cheap enough for a render loop. Another mod's handle
> reads as the type's zero, never as that mod's value.

```rust
use pluto_lib::Settings;

let settings = Settings::new("example");
let on = settings.register_bool("on", false).done();
assert!(!settings.get(&on));
```

### `Settings::set`

![Horizon: inert](badges/horizon-inert.svg) ![Sunrise: works](badges/sunrise-works.svg)

Writes the setting; the game is told at the next moment it lends a host, and `SettingsEvents::CHANGED` fires.

`fn set<T: SettingValueOf>(&self, setting: &Setting<T>, value: T) -> bool`

> Returns `false` — and changes nothing — for another mod's handle, an undeclared
> handle, or a value outside the setting's bounds (a choice past its options, a number
> outside the slider's range).

```rust
use pluto_lib::Settings;

let settings = Settings::new("example");
let level = settings.register_range("level", 0.0..=10.0, 1.0, 2.0).done();
assert!(settings.set(&level, 7.0));
assert!(!settings.set(&level, 11.0));
assert_eq!(settings.get(&level), 7.0);
```

### `Settings::register_screen`

![Horizon: inert](badges/horizon-inert.svg) ![Sunrise: works](badges/sunrise-works.svg)

Gives the mod its own config screen, opened when Config is pressed for the mod instead of the settings page.

`fn register_screen<F: Fn(&ConfigScreenContext) -> bool + Send + Sync + 'static>(&self, factory: F)`

> One screen per mod; a second registration replaces the first. The factory's `true`
> opens the mod's screen over the Mods screen, and closing it returns there with the mod
> still selected.

```rust
use pluto_lib::Settings;

let settings = Settings::new("example");
settings.register_screen(|ctx| ctx.mod_id == "example");
```

### `SettingBuilder`

![Horizon: inert](badges/horizon-inert.svg) ![Sunrise: works](badges/sunrise-works.svg)

A setting being declared, from one of the `register_*` calls.

> The label defaults to `<mod_id>.setting.<key>` and the tooltip to none; `label` and
> `tooltip` override them with other translation keys, and `done` declares the setting
> and returns its handle. Declaring the same key twice keeps the first declaration.

```rust
use pluto_lib::Settings;

let settings = Settings::new("example");
let speed = settings.register_range("speed", 0.5..=4.0, 0.5, 1.0).label("example.speed").done();
assert_eq!(speed.mod_id(), "example");
```

### `Setting`

![Horizon: inert](badges/horizon-inert.svg) ![Sunrise: works](badges/sunrise-works.svg)

An owner-bound handle to a declared setting.

> It names its mod and key and nothing else, so it can be stored anywhere — a static, a
> struct field — and can never reach another mod's setting. The type parameter is the
> value's Rust type: `bool`, `usize`, `f64` or `u32`.

```rust
use pluto_lib::Settings;

let settings = Settings::new("example");
let on = settings.register_bool("on", true).done();
assert_eq!(on.key(), "on");
assert_eq!(on.mod_id(), "example");
```

### `SettingKind`

![Horizon: inert](badges/horizon-inert.svg) ![Sunrise: works](badges/sunrise-works.svg)

What a setting is, with its default.

> The four kinds are `Toggle`, `Choice`, `Range` and `Color`. A kind knows its default
> and which values it accepts; the `register_*` calls build kinds so a mod names one
> directly only in tooling.

```rust
use pluto_lib::{SettingKind, SettingValue};

let kind = SettingKind::Choice { options: vec!["a".into(), "b".into()], default: 1 };
assert_eq!(kind.default_value(), SettingValue::Choice(1));
assert!(kind.accepts(SettingValue::Choice(0)));
assert!(!kind.accepts(SettingValue::Choice(2)));
```

### `SettingValue`

![Horizon: inert](badges/horizon-inert.svg) ![Sunrise: works](badges/sunrise-works.svg)

A setting's value, as the game keeps it and events report it.

> One variant per kind. The `as_*` reads answer the value as one kind or `None`, which
> is how an event callback looks at a change without knowing the setting's kind first.

```rust
use pluto_lib::SettingValue;

assert_eq!(SettingValue::Toggle(true).as_bool(), Some(true));
assert_eq!(SettingValue::Range(2.5).as_bool(), None);
assert_eq!(SettingValue::Color(0x33_66CC).as_color(), Some(0x33_66CC));
```

### `SettingSpec`

![Horizon: inert](badges/horizon-inert.svg) ![Sunrise: works](badges/sunrise-works.svg)

A setting as declared: owner, key, label and tooltip translation keys, and its kind.

> PlutoLib builds these from the `register_*` calls; `check` reports whether the game
> takes the spec, with the reason, before registration ever reaches it.

```rust
use pluto_lib::{SettingKind, SettingSpec};

let spec = SettingSpec {
    mod_id: "example".into(),
    key: "speed".into(),
    label: "example.setting.speed".into(),
    tooltip: None,
    kind: SettingKind::Range { min: 0.5, max: 4.0, step: 0.5, default: 1.0 },
};
assert!(spec.check().is_ok());
```

### `SettingError`

![Horizon: inert](badges/horizon-inert.svg) ![Sunrise: works](badges/sunrise-works.svg)

Why a setting was refused at registration.

> One variant per refusal: the key's form, a duplicate, an empty label or option, a
> choice without a default among its options, a range whose bounds or step cannot work,
> a default outside its range, a colour with alpha bits.

```rust
use pluto_lib::{SettingError, SettingKind, SettingSpec};

let spec = SettingSpec {
    mod_id: "example".into(),
    key: "tint".into(),
    label: "l".into(),
    tooltip: None,
    kind: SettingKind::Color { default: 0xFF00_0000 },
};
assert_eq!(spec.check(), Err(SettingError::ColorAlpha));
```

### `SettingsEvents`

![Horizon: inert](badges/horizon-inert.svg) ![Sunrise: works](badges/sunrise-works.svg)

Setting events: the one is `CHANGED`.

> Every mod hears every change, so a callback's first job is to check `change.mod_id`
> and ignore the settings it does not own — the same discipline as config files.

```rust
use pluto_lib::SettingsEvents;

SettingsEvents::CHANGED.register(|change| {
    if change.mod_id == "example" {
        println!("{} is now {:?}", change.key, change.value);
    }
});
```

### `SettingsEvents::CHANGED`

![Horizon: inert](badges/horizon-inert.svg) ![Sunrise: works](badges/sunrise-works.svg)

A setting's value changed: the player flipped it on the mod's page, a mod wrote it through `Settings::set`, or the game reloaded its settings.

> The change carries the owner, the key and the new value. Drop cached state that was
> derived from the old value here; the new value already reads through `Settings::get`.

```rust
use pluto_lib::{SettingValue, Settings, SettingsEvents};
use std::sync::atomic::{AtomicBool, Ordering};

static VISIBLE: AtomicBool = AtomicBool::new(true);
SettingsEvents::CHANGED.register(|change| {
    if change.mod_id == "example" {
        if let SettingValue::Toggle(on) = change.value {
            VISIBLE.store(on, Ordering::Relaxed);
        }
    }
});
let settings = Settings::new("example");
let on = settings.register_bool("on", true).done();
assert!(settings.set(&on, false));
assert!(!VISIBLE.load(Ordering::Relaxed));
```

### `SettingChange`

![Horizon: inert](badges/horizon-inert.svg) ![Sunrise: works](badges/sunrise-works.svg)

A setting's new value, as `SettingsEvents::CHANGED` reports it.

> `mod_id` is the owner, `key` the setting's key within its mod, `value` what it holds
> now — the whole of what a callback needs to react.

```rust
use pluto_lib::{SettingChange, SettingValue};

let change = SettingChange { mod_id: "example".into(), key: "on".into(), value: SettingValue::Toggle(false) };
assert_eq!(change.value.as_bool(), Some(false));
```

### `ConfigScreenContext`

![Horizon: inert](badges/horizon-inert.svg) ![Sunrise: works](badges/sunrise-works.svg)

What a config screen factory is told when the player presses Config for its mod.

> Just the mod's id today: the factory answers for its own mod, and the screen it opens
> is drawn through the screen API like any other PlutoLib screen.

```rust
use pluto_lib::ConfigScreenContext;

let ctx = ConfigScreenContext { mod_id: "example".into() };
assert_eq!(ctx.mod_id, "example");
```
