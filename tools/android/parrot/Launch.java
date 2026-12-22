package dev.prismaemu.linux;

import android.app.Activity;
import android.content.Intent;
import android.content.pm.ShortcutInfo;
import android.content.pm.ShortcutManager;
import android.graphics.drawable.Icon;
import android.os.UserManager;
import android.widget.Toast;
import java.util.ArrayList;
import java.util.List;

// No command lines or paths cross the exported activity boundary.
enum Launch {
    DESKTOP("","Escritorio","prisma"),
    TERM("term","Terminal","terminal"),
    FILES("files","Archivos","files"),
    WEB("web","Internet","browser"),
    WRITER("writer","Writer","document"),
    CODE("code","Geany","code"),
    CALC("calc","Calc","sheet"),
    EDITOR("editor","Editor","document"),
    APPS("apps","Aplicaciones","prisma");

    final String id,title,icon;
    Launch(String id,String title,String icon) {
        this.id=id;
        this.title=title;
        this.icon=icon;
    }

    static Launch from(Intent intent) {
        String id=intent.getStringExtra("app");
        for(Launch app:values()) if(app.id.equals(id)) return app;
        return DESKTOP;
    }

    Intent intent(Activity host) {
        return new Intent(host,this==WEB?LinuxActivity.class:DesktopActivity.class)
            .setAction(Intent.ACTION_VIEW).putExtra("app",id)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
    }

    private ShortcutInfo shortcut(Activity host,int rank) {
        int resource=host.getResources().getIdentifier(icon,"drawable",host.getPackageName());
        return new ShortcutInfo.Builder(host,this==DESKTOP?"xfce":"parrot-"+id)
            .setShortLabel(title)
            .setLongLabel(title+" · Parrot")
            .setRank(rank)
            .setIcon(Icon.createWithResource(host,resource))
            .setIntent(intent(host))
            .build();
    }

    static void publish(Activity host) {
        if(!host.getSystemService(UserManager.class).isUserUnlocked()) return;
        ShortcutManager manager=host.getSystemService(ShortcutManager.class);
        if(manager==null || manager.isRateLimitingActive()) return;
        int limit=Math.min(5,manager.getMaxShortcutCountPerActivity());
        if(limit<1) return;
        List<ShortcutInfo> items=new ArrayList<>();
        for(int i=0;i<limit;i++) items.add(values()[i].shortcut(host,i));
        manager.setDynamicShortcuts(items);
    }

    void pin(Activity host) {
        ShortcutManager manager=host.getSystemService(ShortcutManager.class);
        if(manager!=null && manager.isRequestPinShortcutSupported() &&
            manager.requestPinShortcut(shortcut(host,ordinal()),null)) return;
        Toast.makeText(host,"El lanzador no admite este acceso",Toast.LENGTH_SHORT).show();
    }
}
