// CryoxideByAddr.java - decompile + disassemble functions at given addresses.
// Usage: CryoxideByAddr.java <outPrefix> <addr1> [addr2 ...]
//@category Cryoxide

import java.io.BufferedWriter;
import java.io.FileWriter;

import ghidra.app.decompiler.DecompInterface;
import ghidra.app.decompiler.DecompileResults;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressIterator;
import ghidra.program.model.listing.Function;
import ghidra.program.model.listing.Instruction;

public class CryoxideByAddr extends GhidraScript {

    @Override
    public void run() throws Exception {
        String[] args = getScriptArgs();
        String outPrefix = args.length > 0 ? args[0] : "/tmp/opencode/decompiled/byaddr";

        DecompInterface decomp = new DecompInterface();
        decomp.openProgram(currentProgram);
        int ok = 0;
        try (BufferedWriter wc = new BufferedWriter(new FileWriter(outPrefix + "-decompiled.c"));
             BufferedWriter wa = new BufferedWriter(new FileWriter(outPrefix + "-asm.txt"))) {
            for (int i = 1; i < args.length; i++) {
                Address addr = toAddr(args[i]);
                Function f = currentProgram.getFunctionManager().getFunctionAt(addr);
                if (f == null) {
                    f = currentProgram.getFunctionManager().getFunctionContaining(addr);
                }
                if (f == null) {
                    wc.write("// ==== " + args[i] + " NO FUNCTION FOUND ====\n\n");
                    println("CryoxideByAddr: no function at " + args[i]);
                    continue;
                }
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
                println("CryoxideByAddr: " + args[i] + " -> " + f.getName());
            }
        }
        decomp.dispose();
        println("CryoxideByAddr: decompiled_ok=" + ok);
    }
}
