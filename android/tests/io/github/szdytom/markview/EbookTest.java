package io.github.szdytom.markview;

import android.view.KeyEvent;
import org.json.JSONArray;
import org.json.JSONObject;

public class EbookTest extends AndroidTest {
    @Override protected void test() throws Exception {
        openReader();
        tap("Settings");
        waitFor(s -> s.optString("panel").equals("Settings(Generic)"));
        tap("EbookMode");
        JSONObject enabled = waitFor(s ->
            s.optBoolean("ebook_mode") && s.optBoolean("ebook_volume_paging"));
        JSONArray starts = enabled.getJSONObject("ebook_page").getJSONArray("starts");
        require(starts.length() > 0, "E-book mode splits the document into pages");
        screenshot("ebook-mode");
        pressKey(KeyEvent.KEYCODE_BACK);
        waitFor(s -> s.optString("panel").equals("Closed") && s.optBoolean("ready"));

        double first = state().getDouble("scroll");
        pressKey(KeyEvent.KEYCODE_VOLUME_DOWN);
        waitFor(s -> s.optDouble("scroll") > first);
        double second = state().getDouble("scroll");
        pressKey(KeyEvent.KEYCODE_VOLUME_UP);
        waitFor(s -> Math.abs(s.optDouble("scroll") - first) < 0.01);
        require(second > first, "Volume keys turn whole pages in either direction: " + first + " -> " + second);

        JSONObject before = state();
        float x = (float)(before.getJSONArray("dimensions").getDouble(0) * 0.8);
        float y = (float)(before.getJSONArray("dimensions").getDouble(1) * 0.5);
        swipe(x, y, x, y);
        waitFor(s -> s.optDouble("scroll") > first);
        swipe(x, y, x, y);
        waitFor(s -> Math.abs(s.optDouble("scroll") - first) < 0.01);
        screenshot("ebook-page");

        tap("Settings");
        waitFor(s -> s.optString("panel").equals("Settings(Generic)"));
        tap("EbookMode");
        waitFor(s -> !s.optBoolean("ebook_mode") && !s.optBoolean("ebook_volume_paging"));
        pressKey(KeyEvent.KEYCODE_VOLUME_DOWN);
        double unchanged = state().getDouble("scroll");
        require(Math.abs(unchanged - first) < 0.01,
            "Volume keys keep their system role outside e-book mode");
        pass("E-book mode pages instantly with volume keys and half-screen taps");
    }
}
