# VOIN consensus, validator storage, and local testnet milestone

This milestone adds an initial weighted-voting state machine, a restart-readable
append-only commit journal, and a four-validator integration test.

## Included

- Unique validator IDs and positive voting power.
- One vote per validator, per phase, height, and round.
- Rejection of wrong-chain, wrong-round, unknown-validator, duplicate, and verifier-rejected votes.
- Weighted quorum of at least two thirds of total voting power.
- Commit decision after a matching precommit quorum.
- Sequential journal records with parent-link validation and durable sync.
- Journal replay after process restart.

## Critical limitations

This is a protocol-development milestone, not a production consensus implementation.
The verifier is an interface only; the integration test uses a test-only verifier.
No production signing keys or cryptographic verification are implemented. Production
nodes must reject network votes until audited signature verification and canonical,
domain-separated signed-message encoding are integrated.

The state machine does not yet implement leader election, proposal validation,
timeouts, round changes, lock/unlock rules, validator-set transitions, slashing,
network transport, state execution, or a complete BFT safety proof. The journal stores
committed block references, not full block bodies or state. It is a development journal,
not yet a production ledger database.

## Local checks

From the repository root run:

    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace

The integration test models four validator identities in one process. It is not yet a
distributed network test over sockets. The next stage adds authenticated P2P transport,
durable vote locks, full block/state persistence, snapshots, and crash/recovery tests.

## Post-quantum security track

Keep signature verification behind a protocol interface. Define versioned signature
algorithms and canonical signed-message bytes before selecting hybrid or ML-DSA
verification. ML-DSA key rotation, address migration, validator identity binding,
and downgrade protection must be designed before testnet keys are treated as durable.
