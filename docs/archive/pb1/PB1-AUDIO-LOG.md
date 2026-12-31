# PB1 AudioLog: local data and client acceptance

The server plays the existing client clips by sending the stock AudioLog RPC to
the log's ready observers. There is no custom sound or fallback timer. Cooldown
uses network time: the initial quiet period is three seconds, and a triggered
log cannot restart until its clip duration plus three seconds have elapsed.
When a new hub is added during playback, stock sends the elapsed clip offset
to ready observers after the object's spawn, including observers already
present. Joining during cooldown does not play it. Scene rebuilds discard
the playback state.

## Release datapack

Use the verified PB1 Dedicated Server installation and schema. In a separate
private datapack staging directory <data>, make the verified schema available
as <data>/schema/schema.json, then run:

    python -I tools/asset-extract/extract.py "<PB1 Dedicated Server>/SCPSL_Data" "<data>/world" identities

Check the new world/identities.json against the existing PB1 fixture. The
AudioLog additions are only numeric _clipSkipSeconds and _audioDuration on
the behaviour that owns each active collider. The four HCZ room prefabs each
have regular, Christmas, and Halloween variants: 12 active prefab records
in total, not necessarily 12 simultaneously in a generated round. Keep old
verified data untouched; update the new candidate's fixture manifest/hashes
before using the new file or staging the release. Reject unrelated changes to
the verified datapack; identities also writes roles and elevators, which do
not need to be substituted for this feature. Old data without the new fields
logs the disabled interaction rather than inventing a duration. No original
audio, assets, binary or extracted datapack should be committed or published.

## Manual acceptance

On stock PB1, in an authorized test session with public listing and Central
Server disabled, find a vanilla AudioLog in HCZ MicroHID, Nuke, Testroom, or
SCP-127. With two clients, have a living FPC player interact with the real
button, then join with the second client mid-clip. Check that the existing
speech comes from the object, the newcomer hears the correct offset, and the
existing client's playback does not reset to the beginning. Keep the second
player near the log for audibility; the client handles positional attenuation.
Verify that a repeated press cannot restart the clip during play or its
three-second tail, and that the log is quiet after a fresh round until
interacted with again. Repeat an available holiday variant separately.

The offline test verifies the RPC envelope, recipient and clock behavior;
it does not establish that the original IL2CPP client plays the audible clip.
