# Trains

Trains run on tracks you lay, stop at stations, follow schedules and obey signals, as in Create 6.0.10. This page says how each part
behaves here. The port's own notes are in [docs/trains.md](https://github.com/leanwrldd/Create-Horizon/blob/main/docs/trains.md).

## Laying track

- Click a piece of track with a Train Track in hand to pick the start, then click where it should go. Sneak-click to cancel.
- While a start is picked, the rails are outlined: green when they connect, red when they don't. The line above the hotbar says why not.
- The coloured ground shows where the track can end. In survival, the items it takes are shown too, in gold when you have too few.
- Hold the sprint key while you click for the longest turn that fits.
- A block in the off hand is laid under the track:

| In the off hand | What it does |
|---|---|
| Metal Girder | Beams beside the straight runs, and girders under the curve |
| Slab | Doubled under the track, single where a curve climbs |
| Wall | On both sides of the straight runs only |
| Any other solid block | Under the whole track. A block under a curve costs two items, as in Create |

Blocks with their own contents (a chest, a furnace) and blocks you can walk through (a torch) are ignored.

## Removing a curve

Break it by hand, or sneak-click it with the Wrench to get the items straight into your inventory. A curve also falls apart, and drops its
tracks, when the block at one of its ends goes.

## Riding

- You can walk about on a moving train. A gap between carriages is a real gap: walk with the direction of travel over it at speed and you
  can fall through, as in Create.
- Sit on a seat, or use the Train Controls, to drive. Driving by hand pauses the train's schedule.
- A train faster than 7 blocks a second hurts whoever it hits, and throws them. Monsters take twice as much. A slower one only pushes.

## After a crash

Trains that collide derail. Click a carriage with the Wrench, then the track where it should stand. The line above the hotbar says whether it
fits. Sneak-click to cancel.

## Signals and stations

- A signal splits the track into blocks, and a train waits before a red one. The Wrench switches a signal between an entry and a cross signal.
- `/train` and `/station` do by command what the screens do: `/train info`, `/train schedule` and so on (right-click a station before `/station`).

## Not tried yet

Trains on a dedicated server, and with more than one player, have had little testing.
