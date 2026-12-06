# Fixtures

`arabic-rooms.snapshot.json` is derived from `samples/arabic-rooms.bimc`, a real Lili BIM model in this repository:
its four rooms with their names, their level and their point, read from the file and nothing added. It is not a capture
from the running app, and it is not hand-edited.

It carries no room area, height or boundary, because the file holds none: the app finds a room's boundary from the
walls around it and its height from its top level and limit offset. Leaving them out means the adapter reports those
rooms as unmeasured, and the check says so instead of passing on a number nobody computed.

The constructed snapshots live inside the tests that use them, marked as constructed.
