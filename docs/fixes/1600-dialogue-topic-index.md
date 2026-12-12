### Dialogue topic index

`TESTopic::GetOwnerTopic` (`0061a310`) walks the data handler's topic list and asks each topic (`00619e10`, first to
last) for the info's id until a topic answers with this very info. Loading a plugin that changes an existing info
asks it once per such info (`TESTopicInfo::ClearData`, to take the info out of its owner): with YUP and the add-ons
5,837 searches of about 68,000 infos each. The fix (`crates/host/src/topic_index.rs`) notes every topic
`TESTopic::InsertInfo` (`00619820`, the one place an info enters a topic) links the info into, asks only those with
the same `00619e10`, and of the ones answering this info takes the first in the list's order. The order comes from a
copy of the list, made again after the sort (`0061a5a0`), the data handler's `ClearData` (`0045dfe0`), an insert
(`0061a380`) of a topic the copy already holds (it can list the topic again, earlier), a changed head node, or when
an answer is missing from it after an insert. So the answer is the walk's, tie-breaks included. JIP LN answers from
a word set as the load links the info, which is the last topic linked, not always the walk's answer. With the fix on,
the typed `topic_search` family goes by address for the run (the fix registers over its member `0061a310`).

Measured 2026-11-07 (measure/topic-index; YUP, the five add-ons and SR556, vanilla preset with only `NV_TOPIC_INDEX`
switched, default typed families, so "off" is the typed walk):

- `NV_TOPIC_INDEX_CHECK=1` with `NV_TOPIC_INDEX=1`: over 5,000 searches (the load, the main menu and Continue), the
  index gave the walk's answer every time; the list was copied twice.
- Profiled load (`NV_PROFILE`): the search goes from 27 of 32 profiled seconds to too small to list. The profiler
  slows every call, so this says where the time was, not how much.
- The final build, fix on, four runs: the first main frame 4.39-5.01 s from the process start every time, the load
  done (its last sort) at 3.2-3.8 s. The index's counters, the same in all four: 5,837 searches, each answered by
  the one topic holding the info, 3 copies of the list's order, 54 ms in all (7 ms of it copying).
- Off (the typed walk), six runs: 7.85-8.61 s. Add-ons only, no YUP, is 4.3 s (measure/yup-load).
- Five earlier runs with the fix on (builds before the counters' line printed) took 7.86-8.02 s, as slow as off;
  three took 4.49-4.64 s. Why is not known. The review suspects a wait before the first main frame that has
  nothing to do with the index: even in the fast runs the first main frame comes about 1.2 s after the load's
  end. So no fixed saving is claimed here.
- Continue (save to world) 3.2-4.0 s with the fix on and off.

