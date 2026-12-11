### Deep Field's scene names and the words about each scene, in English: the source text every
### other language translates. How the ids work and how to add a language: docs/LOCALIZATION.md.

## scene-<kind>: the scene's name, with its one-line .blurb, the longer .details shown as the
## tooltip on its name, and .shared-note, which says which settings it shares with other scenes.

scene-blackHole = Black Hole
    .blurb = A lensed accretion disk and photon ring. Planets bend as they pass behind.
    .shared-note = Planets are shared with Wormhole, Binary Stars and Trinary Stars, disk colors and speed with Star Meets Black Hole, and the photon ring with Wormhole and Star Meets Black Hole. They reset there too.
scene-tidalDisruption = Star Meets Black Hole
    .blurb = A star stretched by tides feeds a stream of gas into the disk.
    .details = A star strays too close and overflows toward the hole. Tides stretch it into an egg, and a stream of its gas peels off the tip, spirals in, and feeds the accretion disk. The star, stream and jets are all bent by the hole's gravity.
    .shared-note = Disk colors and speed and the photon ring's color are shared with Black Hole, and that color with Wormhole. They reset there too.
scene-wormhole = Wormhole
    .blurb = A wormhole showing another sky through its throat, with ours bent around the rim.
    .shared-note = Planets are shared with Black Hole, Binary Stars and Trinary Stars, and the rim's glow and color are the photon ring's in Black Hole and Star Meets Black Hole. They reset there too.
scene-binary = Binary Stars
    .blurb = Two stars in orbit, with eclipses and planets lit by both.
    .shared-note = Planets are shared with Black Hole, Wormhole and Trinary Stars, and the separation and orbit period with Trinary Stars. They reset there too.
scene-trinary = Trinary Stars
    .blurb = A close pair of stars and a distant third.
    .shared-note = Planets are shared with Black Hole, Wormhole and Binary Stars, and the separation and orbit period with Binary Stars. They reset there too.
scene-galaxy = Galaxy
    .blurb = A rotating galaxy with density-wave arms and a dark matter halo.
scene-pulsar = Pulsar
    .blurb = A spinning neutron star with lighthouse beams and a wind nebula.
scene-nebula = Nebula
    .blurb = Glowing gas and dark dust.
scene-planetaryNebula = Planetary Nebula
    .blurb = A dying star's shed shell, lit from inside by the white dwarf left behind.
scene-ringedPlanet = Ringed Planet
    .blurb = A banded gas giant and its rings, each shadowing the other, with small moons in orbit.
scene-auroraOrbit = Aurora from Orbit
    .blurb = Aurora curtains over the night side of Earth, seen from orbit, with the real city lights of Europe, Asia and North America turning by below.
scene-liveEarth = Live Earth
    .blurb = Earth right now, from far above a place you choose: real sunlight and seasons, city lights at night, the Moon in its true phase, and live clouds and aurora forecasts.
scene-gasGiant = Gas Giant Storms
    .blurb = A giant planet close up, its bands flowing and its storms spinning.
scene-protoplanetaryDisk = Protoplanetary Disk
    .blurb = A young star in its dusty disk, ringed with gaps that forming planets have cleared, and jets from its poles.
scene-neutronMerger = Neutron Star Merger
    .blurb = Two neutron stars spiral together, rippling the sky with gravitational waves, and merge in a kilonova.
    .details = Gravitational waves carry off the pair's orbital energy, so they close in and orbit faster and faster: the chirp. Tides stretch them just before they touch. The merger throws out neutron-rich debris that glows from radioactive heavy elements, hot blue at first, then redder as it spreads and cools.
scene-blackHoleMerger = Black Hole Merger
    .blurb = Two black holes spiral together, bending the starlight behind them, and merge into one that rings like a bell.
    .details = Gravitational waves carry off the pair's orbital energy, so they close in faster and faster until their shadows run together. The new, larger hole rings down, shaking off its lumps in a last burst of waves. Each hole bends the light passing it, drawing the stars behind into arcs and a ring.
scene-dysonSwarm = Dyson Swarm
    .blurb = A star wrapped in rings of orbiting solar panels, its light leaking out between them.
scene-roguePlanet = Rogue Planet
    .blurb = A planet adrift between the stars with no sun, seen by the starlight it blocks, its aurorae glowing.
scene-eclipse = Eclipse
    .blurb = A total eclipse of the sun over the horizon of another world, its corona and prominences coming out as the light fades.
scene-quasar = Quasar
    .blurb = An active galaxy whose central black hole fires two jets far out into space.
    .details = Gas falling into the galaxy's central black hole heats up and outshines the whole galaxy, behind a ring of dust that hides part of it. Magnetic fields fling two jets out along the spin axis at nearly the speed of light. The jet coming toward us is boosted far brighter than the one heading away, and its knots can even appear to move faster than light. Where the jets slam into intergalactic gas they puff up into huge radio lobes.
scene-comet = Comet
    .blurb = A coma with jets, a blue ion tail and a curved dust tail.
scene-stellarSurface = Star Close-up
    .blurb = The limb of a star: granulation, spots, loops and eruptions.

## The note under a scene's own controls (catalog::scene_note)
scene-note-star-colors = Star colors follow the star type.
scene-note-pulsar = Slowed down from hundreds of turns a second so the beams don't strobe.
# A real merger the black hole merger's settings match. $name is its catalog name (GW150914),
# $m1, $m2 and $remnant the masses already written as numbers, $note its detection-<name> text.
scene-note-merger-detection = {$name}: {$m1} and {$m2} solar masses made one of {$remnant}. {$note}
scene-note-merger-custom = Real mergers take seconds (stellar) to years (supermassive); every size is paced to the cycle here.
scene-note-galaxy-dark-matter = Outer stars orbit as fast as inner ones, as observed in real galaxies.
scene-note-galaxy-no-dark-matter = Without dark matter the outer disk lags behind. Real galaxies don't do this.

## The black hole merger's detections: detection-<catalog name>, what made each one notable
detection-GW150914 = The first gravitational waves ever detected, on 14 September 2015.
detection-GW170814 = The first heard by three detectors, which pinned down the waves' polarization.
detection-GW190412 = The first clearly unequal pair. Its waves carry a higher harmonic, a third arm in the ripples.
detection-GW190521 = The first intermediate-mass black hole, from holes too heavy for single stars. It may have merged on an eccentric orbit inside a quasar's disk, where a flare was seen a month later.
detection-GW190814 = A 9 to 1 pair. The light partner is the lightest black hole or the heaviest neutron star known.
detection-GW231123 = The most massive merger yet, of two black holes spinning close to the limit.
detection-GW250114 = The clearest signal yet. Its ringdown confirmed Hawking's area theorem.

## Live Earth's Time footer: $when is sky-note-live or sky-note-frozen, $place one of the
## sky-note-sun-up, -twilight or -night lines, $moon the Moon's lit percentage.
sky-note = {$when}. {$place}; the Moon is {$moon}% lit.
sky-note-live = Live
sky-note-frozen = Frozen
sky-note-sun-up = The sun is {$degrees}° up at the place
sky-note-twilight = Twilight at the place
sky-note-night = Night at the place
