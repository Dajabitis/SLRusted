# Network comparison

`benchmark-comparison.md` and `raw/replication.csv` contain the repeated common
owned-message plus encoding workload. It validates observer membership, expected
message counts and total bytes. At 950 objects and 40 observers its clean p50
regressed from 325.2 to 414.2 microseconds; 10% dirty improved from 1758.4 to
1476.8 microseconds. These are synthetic per-tick measurements, not throughput
or end-to-end server latency. A checksum is not proof of byte equality, and the
production packed path requires its own equivalent-work measurement.

The loopback receive-cap test sends five datagrams, verifies at most two are
handled per poll and observes five replies after subsequent polls. It does not
prove reliable delivery under all bursts, prevent kernel-buffer loss or enforce
a time budget. Reset injection, ACK/retransmission under backlog, observer changes
after preparation and complete wire/lifecycle regression remain open.
