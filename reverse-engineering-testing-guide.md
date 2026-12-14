# AI-Assisted Binary Reconstruction
## Comprehensive testing and verification guide

A practical checklist for reconstructing authorized compiled binaries into maintainable source code. The goal is to recover as much observable implementation detail as possible, while explicitly tracking uncertainty.

There are three different objectives: behavioral equivalence (same observable results), implementation equivalence (same algorithms and structures), and binary equivalence (matching generated machine code). None guarantees recovery of the original names, comments or code eliminated during compilation.

## 1. Master checklist

| Category | Purpose |
|---|---|
| Static analysis | Recover structure and logic |
| Dynamic analysis | Observe execution |
| Differential testing | Compare original and reconstruction |
| Function-level testing | Isolate discrepancies |
| Coverage analysis | Find unexplored code |
| Memory analysis | Recover layouts and pointers |
| Stateful testing | Recover persistent behavior |
| Boundary testing | Discover conditions |
| Symbolic and concolic execution | Reach constrained branches |
| Fuzzing | Discover unexpected behavior |
| Dependency analysis | Recover relationships |
| ABI verification | Ensure binary compatibility |
| Numerical testing | Recover exact arithmetic |
| Side-effect testing | Observe external changes |
| Error-path testing | Recover failure logic |
| Concurrency testing | Recover ordering and synchronization |
| Structural comparison | Compare implementations |
| Fault injection | Exercise dependency failures |
| Metamorphic testing | Discover relationships |
| Property-based testing | Discover invariants |
| Mutation testing | Detect weak tests |
| Performance analysis | Identify algorithmic characteristics |
| Environmental testing | Identify platform dependencies |
| Formal verification | Establish modeled equivalence |
| Binary comparison | Compare generated code |

## 2. Static analysis

Extract evidence before executing the binary. Retain assembly and intermediate representations alongside decompiled C.

### Binary metadata
- [ ] ELF, PE, Mach-O or other format; architecture, bitness, endianness and instruction extensions.
- [ ] Probable compiler, version, optimization settings, linker and runtime.
- [ ] Symbols, debug information, relocations, imports, exports.
- [ ] Sections, permissions, entry points, initialization and termination routines.
- [ ] Exception metadata and embedded resources.

### Functions
- [ ] Address, size, bytes, assembly, pseudo-C, intermediate representation and SSA.
- [ ] Arguments, return types, calling conventions, locals and stack layout.
- [ ] Global references, callers, callees, direct and indirect calls.
- [ ] Recursion, inline candidates, tail calls and exceptions.
- [ ] Function pointers, external dependencies, cross-references, candidate side effects and potentially unreachable code.

### Control flow
- [ ] Basic blocks, CFG and call graphs.
- [ ] Conditional and unconditional jumps, indirect jumps, jump tables and switches.
- [ ] Loops, nested loops, termination conditions, early returns and error branches.
- [ ] Dominators, post-dominators, strongly connected components and short-circuit conditions.
- [ ] Identify unresolved and potentially unreachable paths.

### Data flow
- [ ] Definition-use and use-definition chains, data-flow graphs.
- [ ] Register, pointer and memory dependencies; aliasing.
- [ ] Constants, value ranges, signedness, widths, inferred types.
- [ ] Input-output dependencies and globals.
- [ ] Forward and backward program slicing.

### Data structures
- [ ] Struct sizes, offsets, types, alignment, padding and packing.
- [ ] Unions, enums, arrays and multidimensional arrays.
- [ ] Lists, trees, graphs, hash tables, circular buffers and custom containers.
- [ ] C++ classes, object sizes, virtual tables, inheritance and RTTI.
- [ ] Constructors, destructors, ownership and lifetimes.

### Constants and embedded data
- [ ] Strings, format strings, errors and magic numbers.
- [ ] Mathematical constants, lookup tables, masks and static arrays.
- [ ] Default configuration, protocol constants, serialization identifiers, resources and initial values.

## 3. Dynamic analysis

Record actual runtime behavior. Instrument function entry and exit, use targeted tracing to avoid overwhelming the analysis system, and store evidence in queryable form.

- [ ] Function ID, address, module, caller, exact arguments and pointed-to contents.
- [ ] Registers and processor flags; memory before and after.
- [ ] Return values, global state changes, child calls, exceptions, duration and thread.
- [ ] Instruction and basic-block traces, branch outcomes and destinations.
- [ ] Intermediate arithmetic, loop counts, recursion depths and indirect destinations.
- [ ] Memory reads/writes, widths and offsets, stack and heap usage.
- [ ] Allocation sizes/counts, deallocation, reallocations, object lifetimes.
- [ ] Buffer contents and mutation, pointer arithmetic, shared and mapped memory, thread-local state.
- [ ] Dynamic taint: track input bytes into outputs, branches, loop conditions, addresses, fields, calculations, external operations and errors.

Example trace:

```json
{
  "function": "func_00401230",
  "arguments": {"arg0": 17, "arg1": 42},
  "return_value": 59,
  "memory_reads": [],
  "memory_writes": [],
  "branches": ["block_001", "block_004", "block_007"],
  "child_calls": [],
  "global_state_changes": [],
  "exception": null
}
```

Repeated accesses at offsets 0x00, 0x04, 0x08, and 0x10 may suggest a structure, but verify access widths, signedness, alignment, aliasing and calling patterns before assigning types.

## 4. Differential testing

Run original and reconstructed binaries under equivalent initial conditions. Treat the original as a behavioral oracle.

- [ ] Return values, exit codes, stdout, stderr, output buffers and files.
- [ ] Serialization, byte differences, formatting, ordering and lengths.
- [ ] Errors and exceptions.
- [ ] Intermediate values, corresponding branches and loop counts.
- [ ] Calls, external arguments, global updates and memory effects.
- [ ] Allocation and object state.

Test at expression, basic-block, branch, function, object, component, subsystem, integration, end-to-end and operation-sequence levels. Do not require raw instruction equality for ordinary behavioral equivalence; compiler optimizations can change traces.

## 5. Input generation strategies

### Boundary values
- [ ] For every threshold N: N-2, N-1, N, N+1, N+2.
- [ ] Zero, ±1, minimum/maximum, powers of two, signedness and bit-width boundaries, overflow/underflow and alignment.
- [ ] Empty, single-element, minimum, maximum, exact capacity and adjacent sizes, truncated inputs and trailing data.

### Equivalence partitioning
Divide inputs into behavior classes inferred from branches and test representatives plus class boundaries.

### Exhaustive testing
Enumerate small finite domains: Boolean (2), byte (256), 16-bit integer (65,536), two bytes (65,536). Larger domains grow rapidly: a 32-bit integer has 4,294,967,296 values.

### Combinatorial testing
- [ ] Pairwise, three-way, higher-order and full Cartesian products when feasible.
- [ ] Dependent, mutually exclusive, optional and configuration flag combinations.

### Property-based and metamorphic testing
- [ ] Infer and verify invariants against the original before enforcing them: round trips, idempotence, conservation, ordering and monotonicity.
- [ ] Transform inputs by reversing, duplicating, scaling, permuting, renaming, changing whitespace, splitting/combining and repeating operations. Determine whether output relationships hold.

### Randomized and fuzz testing
- [ ] Uniform, weighted, structured and workload-based random data; reproducible seeds.
- [ ] Black-box, grey-box, white-box, mutation-based, generation-based, grammar-based, coverage-guided, differential, stateful and structure-aware fuzzing.
- [ ] Retain coverage-increasing seeds and minimize failing inputs.
- [ ] Bias generation toward untested branches and boundaries.

## 6. Coverage analysis

Track original and reconstruction independently.
- [ ] Function, instruction, basic-block, statement, branch, condition and MC/DC coverage.
- [ ] Edge, path, loop, call-site and indirect-call coverage.
- [ ] State, transition, exception and definition-use coverage.

For missing coverage: extract branch conditions, find influential inputs, generate targeted tests, execute, measure coverage, use symbolic reasoning, then classify remaining regions as reachable, possibly unreachable or unresolved. Complete path coverage is generally infeasible with unrestricted loops or recursion. Branch coverage is not semantic equivalence.

## 7. Symbolic and concolic execution

Model inputs symbolically, derive path predicates, and solve constraints. For a branch requiring x > 100 and y == x*7, a solver can generate x=101, y=707.

- [ ] Path constraints and feasibility.
- [ ] Hidden requirements, arithmetic and bitwise relationships, array indices.
- [ ] Loop and error conditions, assertions, missing paths and input-output relations.
- [ ] Concolic loop: run concrete input, collect predicates, negate an unexplored predicate, solve, execute and repeat.
- [ ] Track solver assumptions, timeouts, path explosion and incomplete environment models.

Tools: angr, Triton, KLEE and Z3, at appropriate abstraction levels.

## 8. Stateful testing

- [ ] Initial/default state and before/after state for every operation.
- [ ] Repeated calls, reordered calls, calls before initialization, repeated initialization.
- [ ] Reset, cleanup, calls after cleanup, construction and destruction.
- [ ] Caches, configuration, persistent storage, sessions, counters, history.
- [ ] State transitions, illegal transitions, exhaustion and recovery.

Infer a finite-state model where useful, and test every reachable state and transition. Record the entire reproducible sequence, not merely its final input.

## 9. Numerical and mathematical testing

### Integer operations
- [ ] Width, signedness, addition, subtraction, multiplication and division rounding.
- [ ] Modulo, overflow, underflow, truncation, sign and zero extension.
- [ ] Left/right shifts (logical/arithmetic), rotations, masks, bit fields.
- [ ] Saturating and fixed-point arithmetic, carry and borrow.

### Floating point
- [ ] Single/double/extended precision, signed zeros, infinities, NaNs, subnormals.
- [ ] Rounding modes, overflow/underflow, precision loss and exception flags.
- [ ] Fused multiply-add, SIMD, order of operations, stability and approximations.
- [ ] Compare exact bit patterns where necessary; otherwise use justified absolute, relative or ULP tolerances.

Different associations of floating-point expressions can yield different results even when equivalent in real arithmetic.

## 10. String, encoding and format tests

- [ ] Empty, single-character, long, truncated and maximum-length strings.
- [ ] ASCII, UTF-8/16, invalid encodings, embedded nulls and termination.
- [ ] Case, Unicode normalization, whitespace, tabs, line breaks and escapes.
- [ ] Locale, collation, numbers and dates, incomplete parsing, delimiters and lengths.
- [ ] Headers, versions, record length, optional/unknown fields, field order and duplicates.
- [ ] Nested records, checksums, endian handling, alignment, padding, partial records and trailing data.
- [ ] Serialization round trips, backward/forward compatibility.

## 11. Error paths and robustness

- [ ] Invalid, missing, null, empty, unsupported and out-of-range arguments.
- [ ] Invalid formats, configuration, state and operation ordering.
- [ ] Missing resources, allocation failure, dependency failure and interruptions.
- [ ] Partial reads/writes, timeouts, exceptions, propagation and cleanup.
- [ ] Retry and recovery, error codes, messages and termination.

Compare failures safely in isolated environments. Distinguish intentional behavior from accidental undefined behavior; do not automatically reproduce defects and memory corruption.

## 12. Fault injection

Deliberately fail dependencies in a controlled harness:
- [ ] Allocator failures: cleanup, retries and errors.
- [ ] Missing files, corrupt configuration: fallback and validation.
- [ ] Partial reads/writes: buffering, retries and rollback.
- [ ] Timeout, interruption, invalid dependency response: recovery and cancellation.

## 13. Operating system and external effects

### Filesystem
- [ ] Open/create/delete/rename files, contents, modes, permissions and offsets.
- [ ] Temporary files, directories, path resolution, locks, configuration and cleanup.

### Processes
- [ ] System calls, environment, subprocesses, IPC, pipes, shared memory.
- [ ] Signals, timers, library loading, exit handlers, stdin/stdout, resources and registry if applicable.

### Network
- [ ] Connections, message fields, parsing, ordering, lifetime, retries and timeouts.
- [ ] Partial messages, connection loss, sessions, version handling, serialization and errors.

Use controlled local services/test doubles and avoid unintended external effects.

## 14. ABI compatibility

- [ ] Exported names, symbol versions, calling conventions, argument order.
- [ ] Register/stack arguments, stack alignment and cleanup.
- [ ] Return representations, struct passing/returning, variadic calls, function pointers.
- [ ] Object sizes/alignment, class layout, virtual ordering, name mangling, exception ABI.
- [ ] Dynamic linking, initialization, exported globals and compatible memory ownership.

Test original consumers against the replacement where authorized and feasible.

## 15. Concurrency

- [ ] Single and multiple callers, thread creation and termination, thread-local state.
- [ ] Mutexes, semaphores, condition variables, atomic operations and memory ordering.
- [ ] Lock order, races, deadlocks, livelocks, starvation, work queues and task ordering.
- [ ] Cancellation, concurrent destruction, thread counts and schedules.
- [ ] Deterministic scheduling, record/replay, systematic interleavings, stress and ThreadSanitizer.

Compare allowed behaviors and ordering constraints, not just one thread trace.

## 16. Environment and determinism

Repeat identical inputs under controlled conditions.
- [ ] RNG seeds, wall and monotonic clocks, process/thread IDs, addresses and ASLR.
- [ ] Scheduling, file order, network, hardware, uninitialized data.
- [ ] Floating-point environment, variables, locale, timezone, configuration.

Compare integers and required binary output exactly, normalize addresses, control clocks/seeds, compare permissible event order and unordered collections appropriately, and exclude irrelevant padding. For genuinely stochastic results test distributional properties.

## 17. Algorithm identification

Different algorithms can have identical outputs. Compare:
- [ ] Operation order/counts, comparisons, swaps, memory access, loops and recursion.
- [ ] Temporary memory, allocation, branches, intermediate transforms, calls and lookup tables.
- [ ] Best/average/worst cases and scaling with input size.

For sorting, test sorted, reverse, random, duplicate-heavy, nearly sorted, equal and differing sizes. Measure instruction and operation counts as well as time. Timing is affected by hardware, caching and scheduling.

## 18. Structural and machine-code comparison

Compile reconstructed code and analyze both binaries with the same pipeline.
- [ ] Boundaries, counts, signatures, CFG, DFG, call graph, loops, branches and recursion.
- [ ] Constants, tables, offsets, blocks, global structures, instruction semantics and external calls.
- [ ] Opcodes, normalized instructions, operands, counts, registers, stack frames, destinations and SIMD.
- [ ] Code sizes, function hashes, sections, relocations and exports.

Try plausible compiler families, versions, optimizations, architecture extensions, inlining, LTO, floating-point options, packing, exceptions, runtimes and linkers.
Identical machine code is strong evidence but cannot uniquely determine original source.

## 19. Mutation testing

Modify candidate implementations to see if the tests notice:
- [ ] Arithmetic and comparisons, constants, removed/inverted branches.
- [ ] Loop bounds and ordering, signedness, widths, masks.
- [ ] Removed state updates, writes or calls, changed return/error values and initialization.

Example: mutate x >= 100 to x > 100. If all tests pass, consider testing x=100.
Mutation score = detected non-equivalent mutations / total non-equivalent mutations. Equivalent mutants should be excluded when identifiable. Use surviving mutants to create targeted tests.

## 20. Formal semantic verification

Ask a solver for a counterexample to original(x) == reconstructed(x), under explicit preconditions and an accurate machine model.
- [ ] Arithmetic, bit vectors, Boolean logic, branch semantics.
- [ ] Memory transformations, returns, side effects, pre/postconditions.
- [ ] State and loop invariants, termination, bounded execution, counterexamples.

Z3, CBMC and KLEE may assist; Alive2 verifies LLVM IR transformations, not arbitrary binaries. Distinguish bounded proofs, full modeled proofs, timeouts and unknowns.

## 21. Sanitizers and undefined behavior

- [ ] AddressSanitizer, UndefinedBehaviorSanitizer, MemorySanitizer, ThreadSanitizer, LeakSanitizer.
- [ ] Static source analysis.
- [ ] Test with multiple compiler optimization levels and relevant compilers.
- [ ] Investigate behavior that changes between optimization levels.

## 22. Domain-specific tests

| Domain | Additional tests |
|---|---|
| Math | Accuracy, special values, convergence |
| Compression | Round trips, block boundaries, dictionaries |
| Parsing | Versions, malformed records, boundaries |
| Database | Transactions, rollback, persistence, consistency |
| Graphics | Pixels, shaders, transforms, precision |
| Physics | Integration, collision, stability |
| Audio | Samples, frames, latency |
| Images | Colors, interpolation, pixels |
| Networks | Ordering, protocol states, buffers |
| Compilers | Parsing, types, optimization, output |
| Interpreters | Semantics, exceptions, evaluation order |
| Firmware | Peripheral models, registers, interrupts, timing |
| Drivers | Device state, I/O, resources |
| GUI | Events, inputs, rendering, accessibility |
| ML | Tensor shapes, precision, inference outputs |

## 23. Proposed multi-engine architecture

```text
Original binary
  -> static analyzer + dynamic analyzer
  -> symbolic engine + fuzzing engine
  -> evidence database
  -> AI reconstruction + AI test generation
  -> compiler
  -> differential / structural / mutation / formal / coverage tests
  -> counterexamples and missing evidence
  -> evidence database (repeat)
  -> validated source, tests and unresolved uncertainty report
```

Use a sandbox, reproducible execution, isolated local dependencies and queryable evidence rather than sending all traces to the AI. Reconstruct functions bottom-up; group mutually recursive or strongly coupled components.

## 24. Per-function reconstruction record

Example values below are illustrative, not measured.

```json
{
  "function_id": "func_00401230",
  "original_address": "0x00401230",
  "reconstructed_name": "process_buffer",
  "status": "in_progress",
  "signature": {
    "return_type": "int32_t",
    "arguments": ["uint8_t*", "size_t"],
    "calling_convention": "inferred"
  },
  "static_analysis": {
    "assembly": "assembly.asm",
    "decompiled_code": "decompiled.c",
    "control_flow_graph": "cfg.json",
    "data_flow_graph": "dfg.json",
    "dependencies": [],
    "global_variables": [],
    "constants": [],
    "inferred_types": []
  },
  "dynamic_analysis": {
    "execution_traces": "traces.jsonl",
    "observed_memory_accesses": [],
    "observed_side_effects": [],
    "observed_call_targets": []
  },
  "testing": {
    "boundary_tests": 120,
    "random_tests": 100000,
    "stateful_tests": 500,
    "symbolic_tests": 84,
    "fuzzing_tests": 250000,
    "differential_mismatches": 0
  },
  "coverage": {
    "basic_block_coverage": 0.99,
    "branch_coverage": 0.98,
    "instruction_coverage": 0.99
  },
  "verification": {
    "mutation_score": 0.97,
    "formal_equivalence": "not_proven",
    "abi_compatibility": "tested",
    "structural_similarity": 0.95
  },
  "source": "src/process_buffer.c",
  "unresolved": ["One branch not reached", "Original names unknown"]
}
```

Also retain tool versions, original binary hash, seeds, initial states, compiler flags, test provenance, minimized counterexamples and evidence supporting inferred types.

## 25. Completion levels and acceptance criteria

These proposed levels are project conventions, not an industry standard.

| Level | Requirement |
|---|---|
| L0 | Discovered |
| L1 | Static analysis |
| L2 | Dynamic observation |
| L3 | Compilable reconstruction |
| L4 | Basic differential tests pass |
| L5 | Coverage validated |
| L6 | Fuzz, boundary and state tests pass |
| L7 | Structural similarity validated |
| L8 | Semantic equivalence under stated assumptions |
| L9 | Specified binary match |

Suggested targets: all exports analyzed; all discovered functions classified; 95–100% reachable basic-block and branch coverage where practical; zero known differential or regression mismatches; mutation score above 95% where appropriate; all required ABI interfaces validated; no unaddressed sanitizer failures; publish unresolved behavior and proof assumptions. These are engineering targets, not correctness guarantees.

## 26. Technology stack

| Component | Examples |
|---|---|
| Static analysis | Ghidra, IDA Pro, Binary Ninja |
| Metadata | LIEF, readelf, objdump |
| Disassembly | Capstone |
| Debugging | GDB, LLDB, WinDbg |
| Instrumentation | Frida, DynamoRIO, Intel Pin |
| Emulation | Unicorn, QEMU |
| Symbolic | angr, Triton |
| Solving | Z3 |
| Fuzzing | AFL++, libFuzzer |
| Properties | Hypothesis, QuickCheck |
| Tests | pytest, GoogleTest |
| Source coverage | LLVM Coverage, gcov |
| Memory | Valgrind, Frida |
| Safety | Compiler sanitizers |
| Replay | rr where supported |
| Binary comparison | BinDiff, Diaphora |
| Formal analysis | CBMC, Alive2, Z3 |
| Graphs | NetworkX |
| Storage | SQLite, PostgreSQL, JSONL |
| Compilation | GCC, Clang, MSVC |
| Isolation | Containers, isolated virtual machines |
| Orchestration | Tool-calling AI agents |

## 27. Intelligent reconstruction loop

Conceptual pseudocode:

```python
while unresolved_functions:
    function = select_next_function()
    evidence = collect_static_analysis(function)
    traces = collect_dynamic_analysis(function)
    candidate = reconstruct_source(evidence, traces)

    while verification_budget_remaining():
        compiled = compile_candidate(candidate)
        results = run_differential_tests(function, compiled)
        coverage = calculate_coverage(results)

        if results.has_mismatches():
            candidate = repair_candidate(candidate, results.counterexamples)
        elif coverage.has_unexplored_branches():
            generate_targeted_tests(function)
        elif coverage.has_difficult_paths():
            run_symbolic_execution(function)
        elif mutation_score_is_insufficient():
            generate_mutation_derived_tests(function)
        elif structural_similarity_is_insufficient():
            refine_implementation(candidate)
        elif formal_verification_is_feasible():
            verify_semantic_equivalence(candidate)
            break
        else:
            break

    save_candidate_and_verification_report()
```

Every generated regression test remains in the suite. Validate with independently generated holdout tests to reduce overfitting. Preserve competing implementation hypotheses and generate experiments specifically to distinguish them.

## 28. Implementation roadmap

1. **Foundation:** static analysis, decompilation, function extraction, graphs and evidence repository.
2. **Behavioral oracle:** invocation, state snapshots, instrumentation and reproducible execution.
3. **AI reconstruction:** source generation, compilation, differential harness and repair.
4. **Advanced tests:** boundaries, properties, fuzzing, coverage and stateful generation.
5. **Deep discovery:** symbolic/concolic execution, taint, data flow and structure inference.
6. **Implementation verification:** mutation, algorithm identification, structural and machine-code comparison.
7. **Formal verification:** semantic equivalence, counterexamples and detailed verification reports.

## References

- angr decompiler analysis: https://docs.angr.io/en/latest/analyses/decompiler.html
- LLVM libFuzzer: https://llvm.org/docs/LibFuzzer.html
- Alive2: https://github.com/AliveToolkit/alive2

## Conclusion

Use decompiled code as structural evidence, the original binary as a behavioral oracle, and AI as a hypothesis generation and refinement engine. Rather than generating code merely until existing tests pass, actively generate new evidence that can disprove candidate implementations. No universal finite test suite can guarantee recovery of exact original source; document confidence, incomplete coverage and assumptions.
