"""`CassieTtsAnnouncer`'s clip database (`CassieLineDatabase.AllLines`).

Writes cassie.json:
  {"database": "Cassie Words", "file",
   "preload_time", "scheduler_offset",
   "lines": [{"api_name", "duration", "type"}]}  # serialized order, 974 lines in 14.2.9

`type` is `CassieClipCategory` (Word = 0); durations drive the server-side announcement
queue (`CassieTtsAnnouncer.TryPlay` computes the total playback time from them).
"""

from __future__ import annotations

SCRIPT_ANNOUNCER = "Cassie.CassieTtsAnnouncer"
SCRIPT_DATABASE = "Cassie.CassieLineDatabase"


def extract_cassie(ex, facility_level: str) -> dict:
    env = ex.load(facility_level, "sharedassets2.assets", "resources.assets")
    announcers = list(ex.monobehaviours(env, {SCRIPT_ANNOUNCER}))
    if not announcers:
        raise RuntimeError("CassieTtsAnnouncer not found in the Facility scene")
    _, obj, script = announcers[0]
    tree = ex.typetree(obj, script)
    if tree is None:
        raise RuntimeError("CassieTtsAnnouncer type tree could not be generated")
    db_obj = ex.pptr(obj, tree["_clipDatabase"])
    db = ex.typetree(db_obj, SCRIPT_DATABASE)
    if db is None:
        raise RuntimeError("CassieLineDatabase type tree could not be generated")
    lines = db.get("<AllLines>k__BackingField") or db.get("AllLines") or []
    return {
        "database": db.get("m_Name"),
        "file": db_obj.assetsfile.name,
        "preload_time": tree.get("_preloadTime"),
        "scheduler_offset": tree.get("_schedulerOffset"),
        "lines": [
            {"api_name": line["ApiName"], "duration": line["Duration"], "type": line["Type"]}
            for line in lines
        ],
    }