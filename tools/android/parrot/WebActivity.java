package dev.prismaemu.linux;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Bitmap;
import android.os.Bundle;
import android.view.*;
import android.view.inputmethod.*;
import android.webkit.*;
import android.widget.*;
import java.net.URI;

// The browser has no JS bridge, local file access or access to content providers.
public final class WebActivity extends Activity {
    private static final String HOME="https://www.google.com/";
    private WebView page;
    private LinearLayout container;
    private EditText address;
    private TextView status;
    private String current=HOME;

    static boolean allowed(String value) {
        if(value==null || value.length()>4096 || value.indexOf('\\')>=0) return false;
        try {
            URI uri=new URI(value);
            return "https".equalsIgnoreCase(uri.getScheme()) && uri.getHost()!=null &&
                uri.getRawUserInfo()==null && (uri.getPort()==-1 || uri.getPort()==443);
        } catch(java.net.URISyntaxException e) {return false;}
    }

    private void open(String text) {
        String url=text.trim();
        if(!url.contains("://")) url="https://"+url;
        if(!allowed(url)) {status.setText("Escribe una dirección HTTPS válida.");return;}
        current=url;
        if(page==null) createBrowser();
        address.clearFocus();
        getSystemService(InputMethodManager.class).hideSoftInputFromWindow(address.getWindowToken(),0);
        page.requestFocus();
        page.loadUrl(url);
    }

    private void createBrowser() {
        page=new WebView(this);
        WebSettings settings=page.getSettings();
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setSafeBrowsingEnabled(true);
        CookieManager.getInstance().setAcceptThirdPartyCookies(page,false);
        page.setWebViewClient(new WebViewClient() {
            @Override public boolean shouldOverrideUrlLoading(WebView view,WebResourceRequest request) {
                boolean block=!allowed(request.getUrl().toString());
                if(block && request.isForMainFrame()) status.setText("Enlace externo bloqueado");
                return block;
            }
            @Override public void onPageStarted(WebView view,String url,Bitmap icon) {
                if(allowed(url)) {
                    current=url;
                    if(!address.hasFocus()) address.setText(url);
                }
                status.setText("Cargando…");
            }
            @Override public void onPageFinished(WebView view,String url) {
                if(allowed(url) && status.getText().toString().equals("Cargando…"))
                    status.setText(view.getTitle());
            }
            @Override public void onReceivedError(WebView view,WebResourceRequest request,WebResourceError error) {
                if(request.isForMainFrame()) status.setText("No se pudo conectar. Comprueba la red y vuelve a cargar.");
            }
            @Override public boolean onRenderProcessGone(WebView view,RenderProcessGoneDetail detail) {
                container.removeView(view);
                if(page==view)page=null;
                view.destroy();
                status.setText("Se interrumpió la página. Pulsa Recargar para reintentar.");
                return true;
            }
        });
        container.addView(page,new LinearLayout.LayoutParams(-1,0,1));
    }

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        Studio ui=new Studio(this);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        container=ui.group(true,0);
        container.setBackgroundColor(Studio.NIGHT);
        container.setOnApplyWindowInsetsListener((v,i)->{
            v.setPadding(i.getSystemWindowInsetLeft(),i.getSystemWindowInsetTop(),
                i.getSystemWindowInsetRight(),i.getSystemWindowInsetBottom());
            return i;
        });
        LinearLayout bar=ui.group(false,8);
        container.addView(bar);
        ui.button(bar,"Volver",false,this::finish);
        ui.space(bar,8);
        address=new EditText(this);
        address.setTextColor(Studio.WHITE);
        address.setTextSize(16);
        address.setSingleLine(true);
        address.setSelectAllOnFocus(true);
        address.setContentDescription("Dirección HTTPS");
        address.setInputType(android.text.InputType.TYPE_CLASS_TEXT|android.text.InputType.TYPE_TEXT_VARIATION_URI);
        address.setImeOptions(EditorInfo.IME_ACTION_GO);
        address.setOnEditorActionListener((v,id,e)->{
            if(id==EditorInfo.IME_ACTION_GO || (e!=null && e.getKeyCode()==KeyEvent.KEYCODE_ENTER)) {
                if(e==null || e.getAction()==KeyEvent.ACTION_DOWN)open(address.getText().toString());
                return true;
            }
            return false;
        });
        bar.addView(address,new LinearLayout.LayoutParams(0,ui.dp(48),1));
        ui.space(bar,8);
        ui.button(bar,"Ir",true,()->open(address.getText().toString()));
        ui.space(bar,8);
        ui.button(bar,"Recargar",false,()->open(current));
        status=ui.label(container,"Web de Prisma",13,Studio.MINT,false);
        status.setPadding(ui.dp(16),0,ui.dp(12),ui.dp(6));
        status.setSingleLine(true);
        setContentView(container);
        String url=state==null?getIntent().getStringExtra("url"):state.getString("url");
        open(allowed(url)?url:HOME);
    }

    @Override protected void onSaveInstanceState(Bundle out) {
        super.onSaveInstanceState(out);
        out.putString("url",current);
    }
    @Override public void onBackPressed() {
        if(page!=null && page.canGoBack())page.goBack();else finish();
    }
    @Override protected void onPause() {
        if(page!=null)page.onPause();
        super.onPause();
    }
    @Override protected void onResume() {
        super.onResume();
        if(page!=null)page.onResume();
    }
    @Override protected void onDestroy() {
        if(page!=null) {
            container.removeView(page);
            page.stopLoading();
            page.destroy();
            page=null;
        }
        super.onDestroy();
    }
}
