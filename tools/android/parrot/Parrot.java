package dev.prismaemu.linux;

import java.io.File;
import java.io.IOException;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Map;

final class Parrot {
    static Process start(File root, String lib, String... command) throws IOException {
        return spawn(root,lib,true,command);
    }

    static Process desktop(File root, String lib, String... command) throws IOException {
        return spawn(root,lib,false,command);
    }

    private static synchronized Process spawn(File root, String lib, boolean console, String[] command) throws IOException {
        if (!new File(root, "usr/bin/bash").isFile()) {
            throw new IOException("Falta el sistema Parrot ARM64 en este perfil.");
        }
        File shared = new File(root.getParentFile(),"parrot-shm");
        if (!shared.isDirectory() && !shared.mkdir()) throw new IOException("Falta memoria compartida");
        File links = new File(root.getParentFile(), "libraries");
        if (!links.isDirectory() && !links.mkdir()) throw new IOException("No se pudo preparar el motor");
        java.nio.file.Path alias = new File(links, "libtalloc.so.2").toPath();
        java.nio.file.Path target = new File(lib, "libtalloc.so").toPath();
        if (!java.nio.file.Files.isSymbolicLink(alias) || !java.nio.file.Files.readSymbolicLink(alias).equals(target)) {
            java.nio.file.Files.deleteIfExists(alias);
            java.nio.file.Files.createSymbolicLink(alias, target);
        }
        ArrayList<String> args = new ArrayList<>(Arrays.asList(
            lib + "/libpr_launcher.so", "--kill-on-exit", "--link2symlink", "--sysvipc", "-0", "-r", root.getPath(),
            "-b", "/dev", "-b", shared.getPath()+":/dev/shm", "-b", "/proc", "-b", "/sys", "-w", "/root",
            "/usr/bin/env", "-i", "HOME=/root", "USER=root", "LOGNAME=root",
            "PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin",
            "TERM=dumb", "LANG=C.UTF-8", "TZ="+java.util.TimeZone.getDefault().getID(), "TMPDIR=/tmp", "SHELL=/bin/bash",
            "PS1=parrot:\\w$ ", "DISPLAY=:41", "XAUTHORITY=/tmp/prisma-ui/auth"
        ));
        args.addAll(Arrays.asList(command));
        ProcessBuilder builder = new ProcessBuilder(args).directory(root).redirectErrorStream(true);
        Map<String, String> env = builder.environment();
        env.clear();
        env.put("PATH", "/system/bin");
        env.put("LD_LIBRARY_PATH", lib + ":" + links.getPath());
        env.put("PROOT_LOADER", lib + "/libpr_loader.so");
        env.put("PROOT_TMP_DIR", root.getParent());
        // A surviving guest process must not keep the display reader blocked.
        if(!console) builder.redirectOutput(new File("/dev/null"));
        return builder.start();
    }
}
