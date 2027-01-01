"""The effects of `rules/fx.rs` and `rules/fan_particles.rs` (module `fx`): the particle types the mod moves itself, and the
one-quad models of the steam and the stock blocks' waves. They only name pictures, Create's and the game's own.
"""


def _particle(pictures, lifetime, size, alpha, **more):
    """`horizon:behaviour` is how a particle looks until its first tick; from there `machines/fx.rs` moves it."""
    behaviour = {"velocity": [0.0, 0.0, 0.0], "animation": "first", "lifetime": lifetime, "size": [size, size],
                 "alpha": [alpha, alpha], **more}
    return {"textures": pictures, "horizon:behaviour": behaviour}


def _pictures(name):
    return [f"minecraft:{name}_{i}" for i in range(7, -1, -1)]


def _faces(*faces):
    return {face: {"uv": [0, 0, 16, 16], "texture": "#0"} for face in faces}


def _model(picture, *elements):
    return {
        "ambientocclusion": False,
        "textures": {"0": f"create:particle/{picture}", "particle": "#0"},
        "elements": [{"from": start, "to": end, "shade": False, "faces": faces} for start, end, faces in elements],
    }


FILES = {
    "assets/create/particles/air.json": _particle(_pictures("glitter"), 60, 0.11, 0.25),
    "assets/create/particles/air_flow.json": _particle(_pictures("generic"), 40, 0.11, 0.25),
    # The jitter is the particle's dice (`fx::ring_tick`): each comes in one packet with nineteen others.
    "assets/create/particles/rotation_indicator.json":
        _particle(_pictures("generic"), 60, 0.11, 0.0, velocity_jitter=[1.0, 1.0, 0.0]),
    # `SteamJetParticle.render`: a cross of quads that stands on the middle of its block.
    **{f"assets/create/models/block/fx/steam_jet_{i}.json": _model(
        f"steam_jet_{i}",
        ([0, 8, 8], [16, 24, 8], _faces("north", "south")),
        ([8, 8, 0], [8, 24, 16], _faces("east", "west"))) for i in range(23)},
    **{f"assets/create/models/block/fx/wifi_{i}.json": _model(
        f"wifi_{i}", ([0, 0, 8], [16, 16, 8], _faces("north", "south"))) for i in range(16)},
}
