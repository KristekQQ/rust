# Thalassa city loadouts

Edit [loadouts.json](loadouts.json) and set `activeCharacter` to a key in
`characters`. Each character references a hook profile, a weapon damage
profile and two skill IDs. Copy a character and give it a new ID to mix
existing profiles. Give a shared profile a new ID before tuning just one
character. Rust validates all entries and resolves the selected IDs on load.

Reload the city page after editing. For Quest, rebuild the native APK with
`bash native/rim/build-apk.sh thalassa-belfry` and install the new APK.
The game reads the packaged catalog at launch. Restarting a round keeps
the same character. Both weapon profiles currently use the same blade art.

## Hooks

- `shotMps` sets the flight speed in metres per second beyond the first
  26 metres of instant reach in XR.
- `returnMps` sets the speed of the returning cable relative to the moving
  hand. A 15 m cable takes 50% longer than a 10 m cable.
- `wallRatio`, `accelerationScale` and `rampSeconds` control the winch
  at full grip on scenery. They tune the gear ratio, acceleration and
  time to reach full pull independently of cable speed.

## Weapons and skills

The six weapon values are base damage for ordinary and critical hits on
the ground, in a dive and at range. A short tap on A and a press on B
activate the corresponding skills in XR. Holding A for two seconds restarts.
Both hands share the two active slots.

| Kind | Effect |
| --- | --- |
| `nextHit` | Adds `bonus` once on the next confirmed melee hit. A miss keeps the charge. |
| `permanent` | Applies `multiplier` after activation and survives a round restart. |
| `timed` | Applies `multiplier` for `seconds` of real time. |

Active slots cannot be refreshed. Melee adds flat bonuses, applies all
multipliers and rounds up once. Ranged hits use the weapon's ranged values
and leave the charge untouched. New combinations of these effects need
only JSON changes. A new effect kind needs corresponding Rust behavior
and HUD support.
