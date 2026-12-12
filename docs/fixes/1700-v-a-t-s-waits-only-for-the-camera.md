### V.A.T.S. waits only for the camera

lStewieAl's VATS Lag Fix (`VATSLagFix.dll`, read in its disassembly), built from the exe. In mode 3
the V.A.T.S. menu's scan (`007f3e00`) measures the target's parts one by one (their place on screen,
`00800a00`; whether each is visible, `007f06d0`); a part not measured yet stays without a chance until
the scan gives up on it: at `007f4058` the code that gives every such part the average chance of the
measured ones (and marks it measured and shown) runs only when more than 2000 ms (`0x7d0`) have passed
on the interface timer (`011f6394`) since the scan began (`011db0dc`); then the menu goes to mode 2 and
shows the chances. The plugin keeps that jump but sends it to its own test: once the menu's
`bHeadingReached` (+0xf8, Xbox PDB; set by `007f3bd0` when the camera has turned to the target) is set,
the give-up runs at once. The row is that test, in a copy of the scan registered at `007f3e00` (the
menu's update calls the scan by address now); vanilla's scan is the translation as it was. One
difference from the plugin: the heading ends the wait only once at least one part has been measured.
With none, the give-up's average is 0/0, and every part still without a chance would get no number
at all (shown as 0%, and V.A.T.S. takes no attack on it). The row then waits for the first measured
part, or for the 2000 ms as the original.

What a player sees: the hit chances appear as soon as the camera arrives, where the original could sit
for up to 2 seconds first, mostly when a part is hidden or off screen. The measured parts keep their own
chances, and the parts the original gives up on get the same average, only sooner. One more difference,
the plugin's too: the scan shows and measures one part a frame, so when the camera arrives within a few
frames of the scan's start, a part on screen that it has not measured yet gets the measured parts'
average at once, where the original would measure it in the following frames and give it its own
chance.

Tested: `vatsmenu.rs`'s `the_scan_waits_2000_ms_unless_the_heading_ends_the_wait` runs the scan in mode 3
with a measured part (40) and one without: the original gives the second the average only after 2000 ms
whatever the heading; the row gives it at once with the heading reached, and waits as the original
without it. `at_the_heading_the_row_averages_a_part_the_original_would_measure_next` takes a part on
screen not yet shown when the heading is reached: the original shows it (to measure it next), the row
gives it the measured part's 40 and marks it measured; with no part measured yet the row shows it as
the original does.

