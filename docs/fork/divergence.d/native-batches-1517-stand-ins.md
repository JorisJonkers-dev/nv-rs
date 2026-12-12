### Cases that stand in members slaterain/nv-rs#1517 adds

- Files: the files of `.fork/allowed-divergence.d/native-batches-1517-stand-ins`
- Upstream approach: slaterain/nv-rs#1517 (open upstream, its CI not run) makes family members of functions that existing differential cases stand in (`00438660`, `004baca0`, `004bad40`, `004bae20`, `004ef9a0`, `0040e690`, `00c46970`, and the Havok `00622290`, `00623150`, `00c8bed0`, `00c8c5b0`); a stand-in over a member runs on one side only, so the harness stops those cases
- Fork approach: the cases name a test-local copy of the family without those members (`STOOD_IN_FAMILY`, `EXTRA_DATA_STOOD_IN`) and reach them by address, as the translation does; the members keep their own cases and no assertion changes. Drop when upstream merges #1517 with its own fix
