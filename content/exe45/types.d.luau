-- Shared types for content/exe45 modules.

export type RingVariant = {
    sprite: SpriteAsset,
    speed: number,
    status: Status?,
    sound: Sound,
    hit_mod: number,
    sand: PanelType?,
}

export type BreathState = {
    hit: boolean,
    ahead: boolean,
    above: boolean,
    below: boolean,
    count: number,
}

export type FlyingShotVariant = {
    is: CollisionType,
    hits: CollisionType,
    hit_mod: number,
    element: number,
    spark: Spark?,
    sprite: SpriteAsset,
    anim: number,
    shadow: boolean,
    highlight: boolean,
    range: number,
    speed: number,
    end_effect: Effect?,
}
