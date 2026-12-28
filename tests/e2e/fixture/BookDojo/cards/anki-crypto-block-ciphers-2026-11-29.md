TARGET DECK: BookDojo::Crypto::BlockCiphers
SLUG: crypto-block-ciphers
<!-- Vet every card: set STATUS to approved or rejected. -->
# Session Cards — Confusion and diffusion — 2026-11-29
<!-- Fronts are the learner's own questions. -->
START
Basic
Front: What is confusion in cryptography?
Back: Making the link between key and output too tangled to follow.
Tags: crypto block-ciphers concept
Rows: D27
END
<!-- STATUS: approved -->
<!--ID: 1796001328500-->

START
Basic
Front: What does confusion hide?
Back: How the key relates to the output.
Tags: crypto block-ciphers concept
Rows: D27
END
<!-- STATUS: approved -->
<!--ID: 1796001328547-->

START
Basic
Front: What does diffusion spread?
Back: Each input bit over many output bits.
Tags: crypto block-ciphers concept
Rows: D27
END
<!-- STATUS: approved -->
<!--ID: 1796001328594-->

START
Basic
Front: Why are rounds repeated?
Back: One round mixes too little; repeating it compounds the mixing.
Tags: crypto block-ciphers concept
Rows: D3
END
<!-- STATUS: approved -->
<!--ID: 1796001328641-->

START
Basic
Front: What does a round key come from?
Back: The key schedule, which stretches the one key into one per round.

```c
for (int r = 0; r < rounds; r++)
    state = round(state, key[r]);
```
Tags: crypto block-ciphers concept
Rows: D8
END
<!-- STATUS: approved -->
<!--ID: 1796001328688-->

START
Basic
Front: What is a block?
Back: The fixed number of bits the cipher turns at a time.
Tags: crypto block-ciphers concept
Rows: D5
END
<!-- STATUS: approved -->
<!--ID: 1796001328735-->

START
Basic
Front: Why is padding needed?
Back: A message is rarely a whole number of blocks.
Tags: crypto block-ciphers concept
Rows: D7
END
<!-- STATUS: approved -->
<!--ID: 1796001328782-->

START
Basic
Front: What does a mode of operation add?
Back: A rule for chaining blocks, so equal blocks do not give equal output.
Tags: crypto block-ciphers concept
Rows: D6
END
<!-- STATUS: approved -->
<!--ID: 1796001328829-->

START
Basic
Front: What makes a substitution box strong?
Back: No simple pattern between what goes in and what comes out.
Tags: crypto block-ciphers concept
Rows: D3
END
<!-- STATUS: approved -->
<!--ID: 1796001328876-->
