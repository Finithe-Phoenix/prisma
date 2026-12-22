package dev.prismaemu.linux;

import android.content.Context;
import android.net.*;
import java.io.*;
import java.net.InetAddress;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;

final class GuestNetwork extends ConnectivityManager.NetworkCallback implements AutoCloseable {
    private final File root;
    private final ConnectivityManager manager;
    private boolean closed;

    GuestNetwork(Context context, File root) {
        this.root=root;
        manager=context.getSystemService(ConnectivityManager.class);
        manager.registerDefaultNetworkCallback(this);
    }

    @Override public void onLinkPropertiesChanged(Network network, LinkProperties properties) {
        changed();
    }

    @Override public void onLost(Network network) {changed();}

    private void changed() {
        if(!root.isDirectory())return;
        try {update();} catch(IOException ignored) {
            android.util.Log.w("PrismaNetwork","No se pudo actualizar DNS");
        }
    }

    synchronized boolean update() throws IOException {
        if(closed)return false;
        LinkProperties props=manager.getLinkProperties(manager.getActiveNetwork());
        StringBuilder servers=new StringBuilder();
        if(props!=null && !props.isPrivateDnsActive()) {
            for(InetAddress address:props.getDnsServers()) {
                if(!address.isLinkLocalAddress()) {
                    servers.append("nameserver ").append(address.getHostAddress()).append("\n");
                }
            }
        }
        File etc=new File(root,"etc");
        if(Files.isSymbolicLink(etc.toPath())) throw new IOException("Directorio de red inválido");
        File tmp=File.createTempFile("resolver-", ".new",etc);
        try {
            Files.write(tmp.toPath(),servers.toString().getBytes(StandardCharsets.US_ASCII));
            Files.move(tmp.toPath(),new File(etc,"resolv.conf").toPath(),StandardCopyOption.REPLACE_EXISTING);
        } finally {tmp.delete();}
        return servers.length()!=0;
    }

    @Override public synchronized void close() {
        if(!closed) manager.unregisterNetworkCallback(this);
        closed=true;
    }
}
