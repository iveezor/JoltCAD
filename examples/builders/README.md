# Build the R42 and Pixel Purr

The editable scenes [racer.forge](../racer.forge) and [arcade.forge](../arcade.forge) work directly in JoltCAD. To change their design procedurally, edit the corresponding Python program in this folder. Both builders use only the Python 3.11+ standard library. Each writes a new file in the working directory and refuses to overwrite an existing one.

Run the following from the repository root. Start with a fresh `drafts` directory.

```sh
mkdir drafts
(cd drafts && python3 ../examples/builders/racer.py && python3 ../examples/builders/arcade.py)
./joltcad run drafts/racer.forge 'mat paint 1E6AFF .24 .23;require;studio_check'
./joltcad render drafts/racer.forge drafts/blue.png 1600 900 48 16
./joltcad run drafts/arcade.forge 'require;studio_check'
./joltcad studio drafts/arcade.forge drafts/Arcade
```

The [R42](racer.py) faces −Y with Z up. Its numbered bodywork uses the named `paint` material. Its four wheel groups begin with `wheel.fl.`, `wheel.fr.`, `wheel.rl.` and `wheel.rr.`. The [arcade](arcade.py) has a `bulb` followed by 24 copies. See the [marquee experiment](../../docs/marquee.md) for a comparison of two ways to build that row.

Use [the world generator](../sunward/) for the third project.
