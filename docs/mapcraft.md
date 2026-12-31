# Modular game environments

This chapter is about halls built from linked bays. For landscapes, villages and streets, and for shipping them to Roblox with collision and a spawn, see [whole maps](assets.md#whole-maps).

**Build the route first.** Leave space to move, frame one destination and check its silhouette from player height. Repeat structural bays, then vary a few of them. Use a clue twice, once in a picture and once as a prop the player can find. Contrast warm, familiar shapes with a dark recess for an eerie scene.

## Enter Mossbell Station

On a blank project this MCP call builds a three-bay amusement railway station and returns the view from the entrance.

```json
{"code":"start kit lobby hall theme=play wear=2;lighting studio 19","preview":{"eye":[0,-3.45,1.5],"target":[0,2,1.9],"fov":55}}
```

After framing the entrance use `viewpoint 0,-3.45,1.5 0,2,1.9 55` and `"preview":"view"` to keep this camera as the room changes. Open `examples/mossbell.forge` or `examples/mossbell-night.forge` for a complete scene. Press V to return to the entrance.

The runner leads through a lit arch toward a carriage across the platform. A toy version of the train on the poster sits below the ticket window. Look closely at the torn tickets, bell and clock with a second call.

```json
{"code":"bounds lobby.booth.*","preview":{"eye":[-0.84,-0.97,1.2],"target":[-1.87,2.34,1.47],"fov":62}}
```

`kit ID hall` accepts the standard `at`, `yaw`, `scale`, `palette` and `accent` kit options. Use a new prefix of up to 32 characters. A collision with `ID.*` objects, materials or effects rejects the batch. The saved history stores just the kit statement for the entire assembly.

| Option | Result |
|---|---|
| `bays=3` | Choose 1–8 linked bays, each 2.4 m long and 6 m wide. The hall runs along +Y from an open entrance at −1.2 × bays to the goal at +1.2 × bays. The slab top is at Z = 0. |
| `theme=plain` | An open-top corridor with wall panels, inset windows, exterior vents, a marked runway and a framed exit. Use `palette` to set the finishes. |
| `theme=play` | Mossbell Station adds a ribbed vault, fluted columns, pendants, an illustrated marquee, ticket booth, luggage, toy train and a 2.4 m platform beyond the arch. Built-in textures set the main finishes. The palette accent colors the entry light and platform lamps. Use `help mossbell` for materials. |
| `wear=0` | No extra damage. `wear=1` adds localized paint chips and dropped tickets. `wear=2` also boards selected windows and adds loose trim and hanging wire. The layout is deterministic. |
| `lights=on` | Both themes include `ID.goal` and `ID.entry`. Play also adds `ID.window`, `ID.art`, `ID.beyond` and one `ID.globeN` per bay. Total point lights are 2 for plain or 5 + bays for play. Ranges scale up to 16.8 m. `lights=off` omits point lights. The kit leaves the scene lighting mode unchanged. |

A 2 m wide central path has 2.5 m of clearance above the floor markings before scaling. In play it continues 1.9 m beyond the arch to the stationary carriage. The platform opens on both sides. Doors, lamps and props are static meshes. Verify player collision and movement in the game engine. To join equal three-bay **plain** halls end to end, offset the next center by 7.2 m along +Y before rotation and scale.

## Edit a single bay

- `links lobby.b0.left.panel` identifies panels sharing that source mesh. Reshape the source to change the entire run. Use `unlink` on a copy before changing its geometry independently.
- `trial delete lobby.b0.left.wear.*;require` clears the first left damage cluster. Each cluster has independent links.
- Replace the poster with a portrait PNG beside the document using `mat travel FFFFFF 0 .65 travel.png;paint lobby.exit.poster travel`. The artwork boxes already show a full image per face. Apply `uv ID 3 2` once on a new sharp box for the same layout.
- `fxcheck lobby.goal .5 0 15` estimates the exit light's visibility from a fitted shot. Change one light with `fxedit lobby.entry tint 719BFF`. When translating the assembled kit, move lights separately with `fxedit lobby.* move DX DY DZ`.
- Use `studio_check` before `studio Folder`. The Studio package includes local lights. A standalone GLB carries the geometry and materials.

## How the artwork travels

The two Mossbell examples use twelve original image textures. Gemini in Antigravity CLI generated the source artwork with its native Nano Banana tool. The surface atlases are split into individual images. The images are compiled into the program and decoded on first use. Reopening, rendering and exporting require no network calls or API key.

- `mossTeal`, `mossBrass`, `mossIvory`, `mossWood` and `mossCarpet` finish the building and its props.
- `mossSign`, `mossPoster`, `mossTicket` and `mossValley` provide the handoff ticket, lettering, illustration and window landscape. A fresh, sharp box has a 3 × 2 layout. Use `uv sign 3 2` to fill each face with the complete image.
- `mossPile`, `mossKnit` and `mossShoe` give Moss a soft coat, knitted scarf and worn leather. Tint the pile and knit with the `mat` color. For example, use `mat scarf B93316 0 .8 mossKnit`.

The example textures are part of JoltCAD's project materials. For your own published game, use your own artwork or obtain permission under the project license.
