// CryoxideXref.java - bounded string-xref evidence export for CryOxide.
// Finds up to 4 occurrences of each ASCII needle, lists the references to
// them, then decompiles (max 12) functions containing those references.
// Usage: CryoxideXref.java <outPrefix> <needle> [needle2 ...]
//@category Cryoxide

import java.io.BufferedWriter;
import java.io.FileWriter;
import java.nio.charset.StandardCharsets;
import java.util.LinkedHashSet;
import java.util.Set;

import ghidra.app.decompiler.DecompInterface;
import ghidra.app.decompiler.DecompileResults;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.listing.Function;
import ghidra.program.model.mem.Memory;
import ghidra.program.model.symbol.Reference;

public class CryoxideXref extends GhidraScript {

    @Override
    public void run() throws Exception {
        String[] args = getScriptArgs();
        String prefix = args.length > 0 ? args[0] : "/tmp/opencode/xref";
        DecompInterface dec = new DecompInterface();
        dec.openProgram(currentProgram);
        Memory mem = currentProgram.getMemory();
        Set<Function> fns = new LinkedHashSet<>();
        try (BufferedWriter out = new BufferedWriter(new FileWriter(prefix + "-xrefs.txt"))) {
            for (int a = 1; a < args.length; a++) {
                byte[] needle = args[a].getBytes(StandardCharsets.US_ASCII);
                Address addr = mem.findBytes(currentProgram.getMinAddress(), needle,
                        null, true, monitor);
                int found = 0;
                while (addr != null && found < 4) {
                    out.write("NEEDLE " + args[a] + " at " + addr + "\n");
                    for (Reference ref : currentProgram.getReferenceManager()
                            .getReferencesTo(addr)) {
                        Function f = currentProgram.getFunctionManager()
                                .getFunctionContaining(ref.getFromAddress());
                        out.write("  ref from " + ref.getFromAddress() + " fn "
                                + (f == null ? "?" : f.getName()) + "\n");
                        if (f != null) {
                            fns.add(f);
                        }
                    }
                    addr = mem.findBytes(addr.add(1), needle, null, true, monitor);
                    found++;
                }
            }
            // Callers of the matched functions (the dispatch switch
            // that selects a chunk handler lives one level up).
            Set<Function> withCallers = new LinkedHashSet<>(fns);
            for (Function f : fns) {
                for (Function caller : f.getCallingFunctions(monitor)) {
                    withCallers.add(caller);
                }
            }
            fns = withCallers;
            int done = 0;
            for (Function f : fns) {
                if (done >= 12) {
                    out.write("\n// (bounded: more functions omitted)\n");
                    break;
                }
                out.write("\n// ==== " + f.getEntryPoint() + " " + f.getName() + " ====\n");
                DecompileResults r = dec.decompileFunction(f, 90, monitor);
                if (r != null && r.getDecompiledFunction() != null) {
                    out.write(r.getDecompiledFunction().getC());
                }
                done++;
            }
            println("CryoxideXref: functions=" + fns.size() + " decompiled=" + done
                    + " prefix=" + prefix);
        }
    }
}
