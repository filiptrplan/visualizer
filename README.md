# Visualizer

A little side project I made with my leftover AI tokens. Nothing serious, it just looks nice while music is playing.

It listens to whatever your speakers are playing (through PipeWire) and flies you through 17 small 3D worlds that react to the song. Calm parts stay calm, drops go a bit crazy.

| | |
|---|---|
| ![Japan](docs/japan.jpg) | ![Deep space](docs/space.jpg) |
| ![Midnight carnival](docs/carnival.jpg) | ![Dream](docs/dream.jpg) |
| ![Undergrowth](docs/undergrowth.jpg) | ![Day of the Dead](docs/day-of-the-dead.jpg) |
| ![Cyberpunk city](docs/city.jpg) | ![Pop-up book](docs/pop-up-book.jpg) |

## Running it

You need Linux with PipeWire, Rust and Chromium. Then:

```sh
git clone https://github.com/filiptrplan/visualizer
cd visualizer
./style-lab/play.sh
```

The first run builds the listener with cargo, then a window opens. Put some music on.

With Nix you only need PipeWire running:

```sh
nix run github:filiptrplan/visualizer
```

Press `t` for the next world, `T` for the previous one and `w` for a random one. Press `a` for auto mode: every new song gets another world in a random colour.

Built with Rust (listening to the music) and WebGL (drawing the worlds).
