package io.github.szdytom.markview;

import android.view.KeyEvent;
import org.json.JSONArray;
import org.json.JSONObject;

public class EbookTest extends AndroidTest {
    @Override protected void test() throws Exception {
        openReader();
        tap("Settings");
        waitFor(s -> s.optString("panel").equals("Settings(Generic)"));
        revealEbookMode();
        tap("EbookMode");
        JSONObject enabled = waitFor(s ->
            s.optBoolean("ebook_mode") && !s.optBoolean("ebook_volume_paging"));
        JSONArray splits = enabled.getJSONObject("ebook_page").getJSONArray("starts");
        require(splits.length() > 0, "E-book mode splits the document into pages");
        screenshot("ebook-mode");
        pressKey(KeyEvent.KEYCODE_BACK);
        waitFor(s -> s.optString("panel").equals("Closed") && s.optBoolean("ready")
            && s.optBoolean("ebook_volume_paging"));

        JSONObject paged = state();
        double first = paged.getDouble("scroll");
        JSONArray starts = paged.getJSONObject("ebook_page").getJSONArray("starts");
        double second = starts.getDouble(0);
        require(second > first, "E-book pages have a following start");
        pressKey(KeyEvent.KEYCODE_VOLUME_DOWN);
        waitFor(s -> Math.abs(s.optDouble("scroll") - second) < 0.01);
        pressKey(KeyEvent.KEYCODE_VOLUME_UP);
        waitFor(s -> Math.abs(s.optDouble("scroll") - first) < 0.01);

        JSONObject before = state();
        float x = (float)(before.getJSONArray("dimensions").getDouble(0) * 0.8);
        float y = (float)(before.getJSONArray("dimensions").getDouble(1) * 0.5);
        swipe(x, y, x, y);
        waitFor(s -> Math.abs(s.optDouble("scroll") - second) < 0.01);
        swipe(x - 100, y, x - 100, y);
        waitFor(s -> Math.abs(s.optDouble("scroll") - first) < 0.01);
        swipe(x, y, x, y);
        waitFor(s -> Math.abs(s.optDouble("scroll") - second) < 0.01);
        swipe(x - 100, y, x - 100, y);
        waitFor(s -> Math.abs(s.optDouble("scroll") - first) < 0.01);
        screenshot("ebook-page");

        tap("Settings");
        waitFor(s -> s.optString("panel").equals("Settings(Generic)"));
        revealEbookMode();
        tap("EbookMode");
        waitFor(s -> !s.optBoolean("ebook_mode") && !s.optBoolean("ebook_volume_paging"));
        pressKey(KeyEvent.KEYCODE_BACK);
        waitFor(s -> s.optString("panel").equals("Closed") && s.optBoolean("ready"));
        pressKey(KeyEvent.KEYCODE_VOLUME_DOWN);
        double unchanged = state().getDouble("scroll");
        require(Math.abs(unchanged - first) < 0.01,
            "Volume keys keep their system role outside e-book mode");
        pass("E-book mode pages instantly with volume keys and half-screen taps");
    }
    private void revealEbookMode() throws Exception {
        for (int i = 0; i < 8 && button(state(), "EbookMode") == null; i++) {
            JSONArray panel = state().getJSONArray("panel_rect");
            float x = (float)(panel.getDouble(0) + panel.getDouble(2) / 2);
            float middle = (float)(panel.getDouble(1) + panel.getDouble(3) / 2);
            float end = middle - 140;
            swipe(x, middle, x, end);
            swipe(x, end, x, end);
        }
        require(button(state(), "EbookMode") != null, "E-book mode control is reachable");
    }
}
