// CryoxideTargeted.java - find functions referencing target strings,
// export an inventory TSV, pseudo-C, and disassembly for cross-checking.
// Usage: CryoxideTargeted.java <outPrefix> <commaSepKeywords>
// Keywords are matched case-sensitively against defined string data.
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
import ghidra.program.model.data.StringDataType;
import ghidra.program.model.listing.Data;
import ghidra.program.model.listing.DataIterator;
import ghidra.program.model.listing.Function;
import ghidra.program.model.listing.Instruction;
import ghidra.program.model.listing.Listing;
import ghidra.program.model.symbol.Reference;

public class CryoxideTargeted extends GhidraScript {

    @Override
    public void run() throws Exception {
        String[] args = getScriptArgs();
        String outPrefix = args.length > 0 ? args[0] : "/tmp/opencode/decompiled/targeted";
        String keywords = args.length > 1 ? args[1] : "3DNow";
        String[] keys = keywords.split(",");

        Listing listing = currentProgram.getListing();
        Map<Address, String> hits = new LinkedHashMap<>();
        DataIterator dataIter = listing.getDefinedData(true);
        while (dataIter.hasNext()) {
            Data d = dataIter.next();
            if (!(d.getDataType() instanceof StringDataType)) {
                continue;
            }
            Object v = d.getValue();
            if (!(v instanceof String)) {
                continue;
            }
            String s = (String) v;
            for (String k : keys) {
                if (s.contains(k)) {
                    hits.put(d.getAddress(), s);
                    break;
                }
            }
        }

        Map<Address, Function> funcs = new LinkedHashMap<>();
        try (BufferedWriter w = new BufferedWriter(new FileWriter(outPrefix + "-refs.tsv"))) {
            w.write("string_addr\tstring\tref_from\tfunction_addr\tfunction_name\tfunction_size\n");
            for (Map.Entry<Address, String> e : hits.entrySet()) {
                for (Reference r : currentProgram.getReferenceManager().getReferencesTo(e.getKey())) {
                    Address from = r.getFromAddress();
                    Function f = currentProgram.getFunctionManager().getFunctionContaining(from);
                    String faddr = f != null ? f.getEntryPoint().toString() : "";
                    String fname = f != null ? f.getName() : "";
                    long size = f != null ? f.getBody().getNumAddresses() : 0;
                    String flat = e.getValue().replace("\t", " ").replace("\n", "\\n");
                    w.write(e.getKey() + "\t" + flat + "\t" + from + "\t" + faddr + "\t" + fname + "\t" + size + "\n");
                    if (f != null) {
                        funcs.put(f.getEntryPoint(), f);
                    }
                }
            }
        }

        Set<Address> seen = new LinkedHashSet<>();
        DecompInterface decomp = new DecompInterface();
        decomp.openProgram(currentProgram);
        int ok = 0;
        try (BufferedWriter w = new BufferedWriter(new FileWriter(outPrefix + "-targeted.c"))) {
            for (Function f : funcs.values()) {
                if (!seen.add(f.getEntryPoint())) {
                    continue;
                }
                w.write("// ==== " + f.getEntryPoint() + " " + f.getName()
                        + " size=" + f.getBody().getNumAddresses() + " ====\n");
                DecompileResults res = decomp.decompileFunction(f, 120, monitor);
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

        try (BufferedWriter w = new BufferedWriter(new FileWriter(outPrefix + "-targeted-asm.txt"))) {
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

        println("CryoxideTargeted: strings=" + hits.size() + " functions=" + funcs.size()
                + " decompiled_ok=" + ok + " prefix=" + outPrefix);
    }
}
