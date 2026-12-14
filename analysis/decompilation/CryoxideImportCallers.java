// CryoxideImportCallers.java - find functions referencing named imports
// (e.g. D3D10CreateBlendState), export an inventory TSV, pseudo-C and
// disassembly for cross-checking the reconstructed state setup.
// Usage: CryoxideImportCallers.java <outPrefix> <name1> [name2 ...]
//@category Cryoxide

import java.io.BufferedWriter;
import java.io.FileWriter;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.Map;
import java.util.Set;

import ghidra.app.decompiler.DecompInterface;
import ghidra.app.decompiler.DecompileResults;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressIterator;
import ghidra.program.model.listing.Function;
import ghidra.program.model.listing.Instruction;
import ghidra.program.model.listing.Listing;
import ghidra.program.model.symbol.Reference;
import ghidra.program.model.symbol.Symbol;
import ghidra.program.model.symbol.SymbolIterator;

public class CryoxideImportCallers extends GhidraScript {

    @Override
    public void run() throws Exception {
        String[] args = getScriptArgs();
        String outPrefix = args.length > 0 ? args[0] : "/tmp/opencode/decompiled/import";
        Set<String> names = new LinkedHashSet<>();
        for (int i = 1; i < args.length; i++) {
            names.add(args[i]);
        }

        // Collect every symbol address whose name matches a requested
        // import (Ghidra may suffix duplicates, so compare exactly or by
        // "name@" prefix).
        Map<Address, String> targets = new LinkedHashMap<>();
        SymbolIterator syms = currentProgram.getSymbolTable().getAllSymbols(true);
        while (syms.hasNext()) {
            Symbol s = syms.next();
            String n = s.getName();
            for (String want : names) {
                if (n.equals(want) || n.startsWith(want + "@")) {
                    targets.put(s.getAddress(), want);
                }
            }
        }

        Map<Address, Function> funcs = new LinkedHashMap<>();
        try (BufferedWriter w = new BufferedWriter(new FileWriter(outPrefix + "-refs.tsv"))) {
            w.write("import\timport_addr\tref_from\tfunction_addr\tfunction_name\tfunction_size\n");
            for (Map.Entry<Address, String> e : targets.entrySet()) {
                for (Reference r : currentProgram.getReferenceManager().getReferencesTo(e.getKey())) {
                    Address from = r.getFromAddress();
                    Function f = currentProgram.getFunctionManager().getFunctionContaining(from);
                    String faddr = f != null ? f.getEntryPoint().toString() : "";
                    String fname = f != null ? f.getName() : "";
                    long size = f != null ? f.getBody().getNumAddresses() : 0;
                    w.write(e.getValue() + "\t" + e.getKey() + "\t" + from + "\t"
                            + faddr + "\t" + fname + "\t" + size + "\n");
                    if (f != null) {
                        funcs.put(f.getEntryPoint(), f);
                    }
                }
            }
        }

        Listing listing = currentProgram.getListing();
        DecompInterface decomp = new DecompInterface();
        decomp.openProgram(currentProgram);
        int ok = 0;
        try (BufferedWriter w = new BufferedWriter(new FileWriter(outPrefix + "-callers.c"))) {
            for (Function f : funcs.values()) {
                w.write("// ==== " + f.getEntryPoint() + " " + f.getName()
                        + " size=" + f.getBody().getNumAddresses() + " ====\n");
                DecompileResults res = decomp.decompileFunction(f, 180, monitor);
                if (res != null && res.getDecompiledFunction() != null) {
                    w.write(res.getDecompiledFunction().getC());
                    ok++;
                } else {
                    w.write("// decompilation failed\n");
                }
                w.write("\n");
            }
        }
        decomp.dispose();

        try (BufferedWriter w = new BufferedWriter(new FileWriter(outPrefix + "-callers-asm.txt"))) {
            for (Function f : funcs.values()) {
                w.write("// ==== " + f.getEntryPoint() + " " + f.getName() + " ====\n");
                AddressIterator it = f.getBody().getAddresses(true);
                while (it.hasNext()) {
                    Address a = it.next();
                    Instruction ins = listing.getInstructionAt(a);
                    if (ins != null) {
                        w.write(a + ": " + ins.toString() + "\n");
                    }
                }
                w.write("\n");
            }
        }

        println("CryoxideImportCallers: targets=" + targets.size() + " functions=" + funcs.size()
                + " decompiled_ok=" + ok + " prefix=" + outPrefix);
    }
}
