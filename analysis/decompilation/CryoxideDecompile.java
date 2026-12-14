// CryoxideDecompile.java - bounded evidence export for CryOxide.
// Writes <prefix>-functions.tsv (all discovered functions) and
// <prefix>-decompiled.c (pseudo-C for a bounded, deterministic sample:
// functions with 'main' in the name, plus the first 15 functions by
// address whose body size is in [50, 5000] bytes; max 25 decompilations).
//@category Cryoxide

import java.io.BufferedWriter;
import java.io.FileWriter;
import java.util.ArrayList;
import java.util.List;

import ghidra.app.decompiler.DecompInterface;
import ghidra.app.decompiler.DecompileResults;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.listing.Function;
import ghidra.program.model.listing.FunctionIterator;

public class CryoxideDecompile extends GhidraScript {

    @Override
    public void run() throws Exception {
        String[] args = getScriptArgs();
        String outPrefix = args.length > 0 ? args[0] : "/tmp/opencode/decompiled/out";

        FunctionIterator funcs = currentProgram.getFunctionManager().getFunctions(true);

        // Inventory TSV.
        try (BufferedWriter w = new BufferedWriter(new FileWriter(outPrefix + "-functions.tsv"))) {
            w.write("address\tname\tsize\n");
            while (funcs.hasNext() && !monitor.isCancelled()) {
                Function f = funcs.next();
                w.write(f.getEntryPoint() + "\t" + f.getName() + "\t" + f.getBody().getNumAddresses() + "\n");
            }
        }

        // Deterministic bounded decompilation sample.
        List<Function> selected = new ArrayList<>();
        funcs = currentProgram.getFunctionManager().getFunctions(true);
        while (funcs.hasNext() && selected.size() < 15) {
            Function f = funcs.next();
            long size = f.getBody().getNumAddresses();
            if (size >= 50 && size <= 5000) {
                selected.add(f);
            }
        }
        funcs = currentProgram.getFunctionManager().getFunctions(true);
        while (funcs.hasNext() && selected.size() < 25) {
            Function f = funcs.next();
            String name = f.getName().toLowerCase();
            if ((name.contains("main") || name.contains("winmain") || name.contains("entry"))
                    && !selected.contains(f)) {
                selected.add(f);
            }
        }

        DecompInterface decomp = new DecompInterface();
        decomp.openProgram(currentProgram);
        int ok = 0;
        try (BufferedWriter w = new BufferedWriter(new FileWriter(outPrefix + "-decompiled.c"))) {
            for (Function f : selected) {
                w.write("// ==== " + f.getEntryPoint() + " " + f.getName()
                        + " size=" + f.getBody().getNumAddresses() + " ====\n");
                DecompileResults res = decomp.decompileFunction(f, 60, monitor);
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
        println("CryoxideDecompile: selected=" + selected.size() + " ok=" + ok
                + " prefix=" + outPrefix);
    }
}
