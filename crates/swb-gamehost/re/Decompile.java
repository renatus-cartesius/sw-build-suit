// Ghidra headless script: decompiles the functions containing the given RVAs of server64.exe.
//
//   crates/swb-gamehost/re/decompile.sh 5fe8f0 514910 ...
//   crates/swb-gamehost/re/decompile.sh all        # every function into all.c, for grep
//
// Output goes to out/gamehost/re/decomp/<function rva>.c (derived from the user's installed game;
// out/ is ignored by git and must never be committed).
//@category swb

import ghidra.app.decompiler.DecompInterface;
import ghidra.app.decompiler.DecompileOptions;
import ghidra.app.decompiler.DecompileResults;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.listing.Function;

import java.io.File;
import java.io.PrintWriter;

public class Decompile extends GhidraScript {
    @Override
    public void run() throws Exception {
        String[] args = getScriptArgs();
        File dir = new File(args[0]);
        dir.mkdirs();
        DecompInterface ifc = new DecompInterface();
        ifc.setOptions(new DecompileOptions());
        ifc.openProgram(currentProgram);
        long base = currentProgram.getImageBase().getOffset();
        if (args.length == 2 && args[1].equals("all")) {
            int n = 0;
            try (PrintWriter w = new PrintWriter(new File(dir, "all.c"))) {
                for (Function f : currentProgram.getFunctionManager().getFunctions(true)) {
                    if (monitor.isCancelled()) break;
                    long frva = f.getEntryPoint().getOffset() - base;
                    DecompileResults res = ifc.decompileFunction(f, 120, monitor);
                    w.printf("%n//// %08x %s%n", frva, f.getName());
                    w.print(res.decompileCompleted() ? res.getDecompiledFunction().getC() : "// failed\n");
                    if (++n % 1000 == 0) println("decompiled " + n);
                }
            }
            println("all: " + n + " functions");
            ifc.dispose();
            return;
        }
        for (int i = 1; i < args.length; i++) {
            long rva = Long.parseLong(args[i], 16);
            Address addr = currentProgram.getAddressFactory().getDefaultAddressSpace().getAddress(base + rva);
            Function f = getFunctionContaining(addr);
            if (f == null) {
                println("no function at rva " + args[i]);
                continue;
            }
            long frva = f.getEntryPoint().getOffset() - base;
            DecompileResults res = ifc.decompileFunction(f, 300, monitor);
            String c = res.decompileCompleted() ? res.getDecompiledFunction().getC() : "// failed: " + res.getErrorMessage();
            File out = new File(dir, String.format("%08x.c", frva));
            try (PrintWriter w = new PrintWriter(out)) {
                w.printf("// %s at rva %08x%n", f.getName(), frva);
                w.print(c);
            }
            println(String.format("%s -> %s", args[i], out));
        }
        ifc.dispose();
    }
}
