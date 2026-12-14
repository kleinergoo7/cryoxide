// CryoxideXref.java - decompile functions referencing given data addresses.
// Usage: CryoxideXref.java <outPrefix> <addr1> [addr2 ...]
//@category Cryoxide

import java.io.BufferedWriter;
import java.io.FileWriter;
import java.util.LinkedHashMap;
import java.util.Map;

import ghidra.app.decompiler.DecompInterface;
import ghidra.app.decompiler.DecompileResults;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressIterator;
import ghidra.program.model.listing.Function;
import ghidra.program.model.listing.Instruction;
import ghidra.program.model.symbol.Reference;

public class CryoxideXref extends GhidraScript {

    @Override
    public void run() throws Exception {
        String[] args = getScriptArgs();
        String outPrefix = args.length > 0 ? args[0] : "/tmp/opencode/decompiled/xref";
        Map<Address, Function> funcs = new LinkedHashMap<>();

        try (BufferedWriter w = new BufferedWriter(new FileWriter(outPrefix + "-xref-refs.tsv"))) {
            w.write("data_addr\tref_from\tfunction_addr\tfunction_name\tfunction_size\n");
            for (int i = 1; i < args.length; i++) {
                Address dataAddr = toAddr(args[i]);
                for (Reference r : currentProgram.getReferenceManager().getReferencesTo(dataAddr)) {
                    Address from = r.getFromAddress();
                    Function f = currentProgram.getFunctionManager().getFunctionContaining(from);
                    String faddr = f != null ? f.getEntryPoint().toString() : "";
                    String fname = f != null ? f.getName() : "";
                    long size = f != null ? f.getBody().getNumAddresses() : 0;
                    w.write(dataAddr + "\t" + from + "\t" + faddr + "\t" + fname + "\t" + size + "\n");
                    if (f != null) {
                        funcs.put(f.getEntryPoint(), f);
                    }
                }
            }
        }

        DecompInterface decomp = new DecompInterface();
        decomp.openProgram(currentProgram);
        int ok = 0;
        try (BufferedWriter wc = new BufferedWriter(new FileWriter(outPrefix + "-decompiled.c"));
             BufferedWriter wa = new BufferedWriter(new FileWriter(outPrefix + "-asm.txt"))) {
            for (Function f : funcs.values()) {
                wc.write("// ==== " + f.getEntryPoint() + " " + f.getName()
                        + " size=" + f.getBody().getNumAddresses() + " ====\n");
                DecompileResults res = decomp.decompileFunction(f, 120, monitor);
                if (res != null && res.getDecompiledFunction() != null) {
                    wc.write(res.getDecompiledFunction().getC());
                    ok++;
                } else {
                    wc.write("// decompilation failed\n");
                }
                wc.write("\n");
                wa.write("// ==== " + f.getEntryPoint() + " " + f.getName() + " ====\n");
                AddressIterator it = f.getBody().getAddresses(true);
                while (it.hasNext()) {
                    Address a = it.next();
                    Instruction ins = currentProgram.getListing().getInstructionAt(a);
                    if (ins != null) {
                        wa.write(a + ": " + ins.toString() + "\n");
                    }
                }
                wa.write("\n");
            }
        }
        decomp.dispose();
        println("CryoxideXref: functions=" + funcs.size() + " decompiled_ok=" + ok);
    }
}
