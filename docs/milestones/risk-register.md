# Risk register

| # | Risk | Likelihood | Impact | Mitigation | Owner |
| --- | --- | --- | --- | --- | --- |
| 1 | Simulation economy drifts (inflation, hoarding, collapse) over long runs | High | High | Invariants + multi-year soaks in CI; scenario shocks; metrics CSV per run | Economy |
| 2 | Parallel workstreams break each other's code in the shared crate | High | Medium | Ownership map, stable public functions, CI gate on every PR | Core engine |
| 3 | Unreal and engine state diverge | Medium | High | Unreal reads views and sends commands only; JSON Schemas generated and drift-checked | Unreal |
| 4 | Simulation cost grows faster than population | Medium | High | Fidelity tiers (ambient/persistent/important/human); measure citizen-hours/s each soak | Core engine |
| 5 | Generative AI mutates authoritative state or leaks private memories | Medium | High | AI issues commands as `Issuer::Ai`, only for AI citizens; views hide private memories | Narrative |
| 6 | Save format changes strand player worlds | Medium | High | Versioned envelope, `migrate` step per version, hash check on load | Identity & persistence |
| 7 | Cultural misrepresentation of a South Asian-inspired setting | Medium | High | World bible review; original names and institutions only | World & art bible |
| 8 | No GPU hosts for Unreal builds and renders | High | Medium | GPU blueprint before Phase 2 claims; never claim unobserved builds | Unreal |
| 9 | Chat abuse and griefing | Medium | High | Safety pipeline before any public multiplayer test | Chat & safety |
| 10 | Scope: AAA ambition vs. a small team | High | High | Phase gates with evidence; headless sim proves systems before art spend | Lead |
