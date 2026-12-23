// Mister Download Manager's download button over videos (a content script, in every page and
// frame). Our own design: a pill of dark frosted glass at the video's edge that appears while
// the pointer moves over the video (or it has the keyboard's focus) and fades when the pointer
// rests or leaves. As it appears the app looks the video up (an embedded player's own address,
// which yt-dlp understands, with the video's own address when it has a plain one, #703): its
// chip then names the best quality, which one click downloads without the app's window; a video
// that plays a plain file needs no look-up and is downloaded as a file. Its menu (the arrow)
// lists every quality with its size, opens the app's Download video window for the rest (as
// does a click when nothing was found, or with an app that can't look up), hides it on this
// video, keeps it off the site (the app's Options → General → Download panels lists those
// sites), or opens those settings. After a click it says what happened in its own colour, with
// the one action that helps. It can be dragged along the video's edge, and stays where it was put
// on that site. The app decides where it may show at all (the native host: integration on, this
// browser captured, the button on, the site not excluded).
(() => {
  // One button per page: a copy cut off from the extension (after an update) gives way to the
  // new one. Chromium runs the new copy where the old one ran, so it stops the old one here
  // (`teardown`). Firefox gives the new copy a world of its own: it can't reach the old copy,
  // whose listeners died with it while its button stayed on the page, frozen where it was, shown
  // if it was then: two buttons over the video (#336, seen in full screen). Any button already
  // on the page is such a copy's: it goes.
  const prev = globalThis.__mdmVideoButton;
  if (prev && typeof prev === "object" && prev.alive()) return;
  if (prev && typeof prev.teardown === "function") prev.teardown();
  for (const old of document.querySelectorAll("mdm-video-button")) old.remove();
  // An XML document (a feed, a page's answer in a frame): its elements are no HTML ones, so it
  // has no player and can't hold a button.
  if (!document.createElement("mdm-video-button").style) return;
  const ext = globalThis.browser ?? globalThis.chrome;

  // A video worth a button: big enough to be content, not a short muted looping clip (an
  // animated picture or a background). A sound player (<audio> with controls) gets one too.
  const MIN_W = 200;
  const MIN_H = 112;
  const MIN_AUDIO_H = 24;
  const CLIP_S = 15;
  // Shown this long after the pointer last moved over the video, kept while it is on the button
  // (#741: 1.5 s, it was 2.6); then faint (still there to find, over less of the picture) for
  // FAINT_MS before it goes, and faint LEAVE_MS after the pointer left the video (fadeState).
  const IDLE_MS = 1500;
  const LEAVE_MS = 400;
  const FAINT_MS = 3000;
  const INSET = 8;
  // Outside the player (#1735): this far from its edge.
  const GAP = 6;
  const DRAG_PX = 4;
  // Our app icon (extension/icons/icon-48.png, as data: no extension file is exposed to pages).
  const LOGO = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAADAAAAAwCAYAAABXAvmHAAAUXUlEQVR4nMVaCXiU1dV+7/2W2TKZmeyQjYRNdiRSVNSAsrjgghqwWmtLLW7VulRtbW2IttbftVq1BdSq1KWJv0VRqEJlk00IBIIhbElIIMtkksw+8y333v/5JoFK1ap/a3uefM/zzcxdznu2e865Af4zRI6/DDl1enHhyBmDgQrp5CHl8qfHfe2Fv0FK7TFs2Pkqt2tvE0hncQgNIB0UdDuV6Dvpsvx+be278f7hFrAaDkB85cW/WaqkQBUfMmb6BFlS6rjFFrH+KCiVkEzGEI9FW4QQLyiGsaSra49/YKKlIfZlq9Nvmv3y8nXWHkQSmEII5UIIg3MuBDiPx8JmJBxkIGQIlZQHDUXZ7SsouwsYrfYznzKr/y6A9Tk5lswFIeRCgFBAUAJChADVDUOmVJKE4JwxwwRBHqX0sYwC21Zv3rhzgPXmAI/kP2lC5FP2m3o/Y+bMnO5OfkgI6rZUQCgljJmIREIgIBCif7iwCJxRKslEQAiwqt6jdVUDa1lALN/4RjVg2W0/NxUV0ujRFYr1um+7dhUzJDcX3KQSCKWArusWhynmjz8WYAIiC54yMkGIssg3aMI7GRnfSh9gnn7jGqiurpbmz5/Pjkt14eIyJbAro6GzhQ7tbDVELMKpJFPoPAIBDs5SKE6wIiAG3oj1vUElSWG6tt2MBS6MRjsC/6DhfxsAUl5eLu1vjf9aktXLZVmOO5z2Hf5msXh1j3uSCufvO8KcdbdB+mSbjg9XBLBvcxAsKaC4KYhEICwgJ9EAKCEM09AUburbY2pkOrq6EgM/9qvsq3IoBAhJrQfMq6mg/mx/au7653IoKiqY5+ePFCNmHBacpxa1O52gxI7J56bp3/+5V8krtiHJKbHcuC7Si8YdGna+HsbhVVEYEQbJLaUMCMfj7AAxQwMzkgaRFEVw9odY78GbPh1ivwqAT6lMWBH8Cw8Yj23oayLNMV/IggktQWRuyty0I7/Uh5ueHoqJ072o9/ehg8VBHHZEALTs1tHwYi/8K/tSa1CnnNKGJS3OOAzNOt+EaTm2AFsXDRyc/mmH/iwAIVJR7uTvQG5rLytcnF/bel/XpNnZOe7QgY60kQc77CVdAXtmb1C1JwybnmhP2M0Xar9L26MS8osIH1wqkJ4LBKLE21aLbz80GDnzFfT4GSJxgjAnSKgKYlRFx8Yo2p9qhdYYAU1XUwedkYyDc8YJpRRCHDK5eV6yr6ltgO8vAHBc5ELQM2tnzYDMFm+e+LfSO5svvvfN0N3fmmJfemp7nxhy5KgPfQE7dKGCywpEPAxOfaBSEaTkUBhFpwE2e/82xwB1/R/h/ehZTPyeB8N+kA2WLqMnwBHSKWJcQdJhQzxM0fdsE7TlbRB2CtPU+QA3QUrM0yOBpoP/GE7JZyS/9t08jxzSQmdf03dZXckIP8ufc1ZOnGfnFTx+IDyDvvJeB7SIAKI2QOOgRPfzeOwQck4fd8HUXGc7xkq7A3kY5uhEthxAnqMXDlnDxvpR8K+ug/v9X8E5KIGSWwrhnpmFoCYhEiZI6Ap0aoNut0F/sxXJp2thmSKhksQYuyQRPLSi/2ROHW4nSP6MrQvvlFBkQi3dsPKqFSHqZ3z2Etl1132nNDf/tfvg1llG7yhZ6tFaALNGlukqX/fgvcr537n/9jPWnUaYn6xoPoJzMlqRr4bRE/XguvFroUgGPj5wCrTxc0Dc6cBfH0DdrfvhPrcHvoUlMEdmQQ8SaHGCZJDBNn84sjIZ89+3U4KTLfsi5k/WQHW1hOxsMsH2YC6HM7fe+PEg6Eo70ulbUL0ePL3iEWSiijrIz3hQex6/qwqnEL8mqh+5dGXFVOeH4kCwkNQHcrGnoxBOWcfG5kmonPFnvPbx2ahrGQpuUnAuQRzZj9zaXyK5YxdYmgLnFQWgFafAcKdBC3Cku02ROVxC4Ld7o+2PrBsJEevsj4H/5CQm8+YxTJ9uGsRzG5fszynlM9/764xLjjiQ3Erc0RccQ5o+caNvGn/wvifw9KKoNVEsFs+PGx6pmKB8ZPQYbhLSgSUb52B8XhsK0vuQiNhQ9c5V+LhxFExDSoVIniBwFhbj+89n47S7i2FTbYguOYLEjzfC+LANwqXClmtjnCjEs3D4yxbzZUtukD+P+X4NVFZSVFVxZeP7ZYaknlqsLV8TDEm+qyY0fC+rKO16T7Luu/dcXB+WR7dPNp8Z+hCq96pk3lidLjGuVLPkmmfKHzUGpweVrqSEOGfoCuejyNsDfygbNVvLsfPgKNidGphJYWoyhmS1INMRgEuJY9zoTaCBdVj3VBBH18bANA55dqFIu6wY8jC7Jsa6RjZl/E9rv3Gn6oTPpNcyLh4sYZEQ5sY115Ps7BvDnZOKE0Z9kcshvE7qcMIpcwzSfsiB81FZ+TAqxhgzXqlzrQ7Jj08bvF0MyTgmtYbTEWEaJKpiWE4zNu07DdWbZoKCQJYMmJqVhBJYKahlRsXZbRhfvBtFOc1IFBXAfGAcjmxuQfM7x+Bfd4zENx4FyXBa+cZL2UUTVpmm+UZfe83x8HlSiKcoW2imsttg4f2iw396eFvfSKN73Jkr145pjeuJeWsPT/Gn5e662SUCJcAiao3dEB7yHdhRlEX8LGyAMqUb6c4wXGoIf/loOv6wfD6CoXQEQh4ITiAM6xEgJkOwz4NBvk44bXHsaRmBcIhiZ+158Iw/G3OWlGLq0slg+YUwQ1EVlE6nRHlEke31WYUTbh9g/qSELsVQxrv3jMrUF4/DOeduYzqZRkpL7mlsHO75te3NmhaR+1HJncsyI89O6cG0dalJhqlcBx1if1c+MXgI766fgRfeuhorN52Nt96/0AqtIIxDMk0IXUCYIvWZxyVMKN2DXHcXHn7pJ3j9/Xl4Y+U1cKeF4JT90GNpGFLuxZDrpiIUpYhH+1g8GjYNXfNIVHkyu+DU7/f7wt/r6X40KiB5eLKs8dtZ3sxIh2hpeUpVoqt/cuzyqX2mPrl+6dxB5Bcrt1pOjgd7CqGRSUhy0rw/l4biKnpDXuyoH4/d+0fC5+kCNQRgcnCTQJiAMNAPJEFh6gKqGkLlTffhgtPfQ0d7ITZtnoa27sGIaDYE2gRKzuVwjp4IlkgIJgSSiXgyHo+Bc3N+P9v9eVg/gEpBe2c9ss+//KzMQF3xxWPL6/eJEQUJc+p4V5Er+vjSU5pGn+05uF8o9P7Sww97YNrGcNlhI/EkC7R6yUNL78aZ4zbj4unLcXD/KbDTGFgCYGE7CGMDpmOAxWyYduZ63DB3Kdzublhn7LgJe3HjwsewYMED8HqPIZSwY8+O09Dpz0POtFwwwylTicpUlu2moXcmEvEn+/1g/Qk/kLHIsitBIb3efOSq36w6AsKkLT9aw+Lq4vouW4vNk/3y7beueGLfHvtrHUF1Ae1mfdxtHe6mIISj+UgRHl78E5x/znsYO6oWkyd9gkjIhj37xqOxaRyoPQ4u0mC3hTE542V0HjGg5vug6RxHa3UwVYKjVEGozQc4w0gYLtG2bSwpKovEmZT1GhHdAcHlOpkl1kQi7T0DjnwiGp2UCxV98L0nqKCjWjpn3omupM1WsvnqOafj7gvyAjjWqdxhywi/+dMr3j4L46RXkejj4ESmCiC4BCJs+NGCh+Du3QJPkRd2nxtPPn8bmjtPhRLZA8+ORaA9ByGoiqk3D0JnQwKNqwJQnRKKL83H8BuHo6mxAHs3nSPioUxkSP+bMLaZY0K7f9byqdjzmbKy3wfuWX8mbt95KRfopU62DxuaekkwuJkeLGnde0i6/8kt6VF/xOh0cD63pHJRmUPZR2mSyYRrlkdDxCnGjNmCLQ+vxpsPJdCwC4joBDffuAQTvU/D9t4tkPx7waktlSJ/+GhbinnZ3p8yN77YhJ2/2YecUa2wZ5iE9wYR2dHrlHpfq7v0sdPmW8yXLSxTvvgkNpQjQOzQ0dkv/arpd+VroXguAsfhJM99Yv97p6QbEntqi5Fp/+Cgd4OU2TPMfs76Xbyb9UIwCKusIgLZylYc+uAohs3wYeRFGYhpFNve6ET3n56FjQTBlHRY44lEYbNrUGwMwqpuCKBmqOhc0YyddzcheFgFMosJG3m+0PsMTxvJe+M+87K7a5fUGuVrP9tmOTmdrqykpDVnKQTJEM7oTZLXVcZN4/6CsqaXfCOiT5dmQlHC2tWTiw8NWr3yymtWv11xqmTThCAOmpXTDPKXOxBvj6JgaibMBEfnnigkmwIqW6WcVQqZIMk+JEovgxw7BrmzDsKZ3l8jEQIW1YC0LLD0QsjdezkRSdF34wxMmiWkOSMO/eqB3DX3V4pyuYr8PakbACBIfwl6opAhqKimxNXxe5KVWIe0pHCNC/ysdLxjXC7v6Zrk6No7qjB63vLqGfwvr19F4dIB1Q1nfBO89VUINDBIioDiVKymCSRZ668WVQ+0IRciPnoBaLQTGYcegHm4CVyXQBSAyhaWJKDHwNMHIXHReJhjsgULC3bOeRH5olHN99zrW/totaiQ5pGaLykprebADY9lYmiDRsz8dtnOmKs4eOvwUsKY7mxLOnwfnJF3TB1/lJDHX7mMtLbkw55v4KxZryC+twHdu5Jg8Qg4ZAR6JsBwjYCRPRHcXQhiRCGSHKMvXw3q34vglgC0tiTMGGAYPm66y4helF8vJu/KJ6aUSYXGTUPi11zeJZ81snPWTcqG1RWiQqohNezzAZRXylhfZWLuU7cTosymk47+gZvqLBHX/obMtPuRSDZiWnFjZjZb9IuitawwqUtVz8xF/cbJGDZnKyZdtAXJpAO9xzLQVDcO7QfGApQDRhKwHN/kICyKUVevh5otwCnFsQ3DAFVDz44JDI4MCX1kljz+rhCXSz8i0CSW4CJ7MKMLLz/SVjIoMvYH2BwlX9jYWr+oP85yvpxQtoH94qG3cSiUJD3091I0NlEq9l2lrm0q/IH3rVc6hSHtJUF+ye0v4owr30RS60V7B8f+TUXY9OJstO8oBLRuIBYAjBigayB6DCJuR+/hQeA0BP+mXPTtGITwnsEc8SQlHbuaEH1us1m1/GNEY9cLJlOJcHQfADva5ymKaPabCYGoRLn01doql/2mjNiS18Gu3QpFBi1kr1IPdeRl9vz2vDM6f6fYbBPO8Ma4y2HSYI8bKzcPwdtPzQBUCuqzDFWBEBTCZIDJUn4hDAm2vCDseT0IbS4BnDoIT5qCyjL00HysubYa11Xa8XJVUrrz+leIy3Yt69b1M8+NKpdd0H34jdf6RtcurDX/eWuxolpKPURQknTvIXp8ARR7LWtUtKFnH3qflPKV61qzhqxrTsf6IxnUp3kxJUfgngva8EjVKpw64gC4PwTeEYLo7QCNdULSe0CSvSDMD63JBDsMTDtvKyStk4kkkWXD/+cU89a+Q6yUURCm8Z8ikoyAcyUa4KCSNPTsc7NGWJL4+p25GyvHUm92PY+EXyi4tMmrZnmuIMGIVXDJBU4dl+cnUeI1oDhM+OMSamtzUftBPhp2ZCDa4+qPGzYOova3EMfcU4vHZx/g2+uG0qVPjPi4ZdkdU9aKSnn6InCr0LJ6rKipYbYfXVutJZ0V51/Ypc+em1TaW8w5j5asWfkVAQiCinkUPh/FkiUGvemB7wqn+xYRDd9pn9R5pcm8t3vVEM8ZoVPIDDmKgZEZDCVeINtjghKBnmNOHNqdgX21mTjU6EaX3w4zoEC65jCeuaVFFLqsEC6OhRPk3qudr75u7WqFy/tW5cnXOPawqieLbsucID++8IZ2LS1TsgV79BmPFqz529fXwEAJikt/7CVZg98QSaOBnNLjELL0Q5uqk7zhJrVncYAJZKsmhnsYSr0M+V6OdBuDAYFAH0Gg045AUxo6FIEZZySRS2UhqQpRFYFYIvnc3m2H7qqavj55fNvxT1z58LS5/N6CvBhvO6Zqhxvtpavm1HT+/5q7lZUyqhYx6doHLuEO1zza1fMiRunzeDpZYNWP3jxQTwkBtXMwg8FJGXIdHHkuhhwXQ14aR2aagM9OYIcMI+mATBRIQrJsmjvsstSrRba39oTv2BvrcBUPUirA5WtMA8qBVre8Ya2yquOuP11YUV3xFaPQl9Elt44mXH2FZMtlJF9jjHIiy6DuwYArH1CcALMqMi5gIwxulSHTbgESyHMK5DolZNgUuGUVqnV5IDiTHEJK8Bje2xbHjgYJusbR0yeZfVGHjLBxNp7740eWf/xrACxz6hgsYckNBubemENitseIS72WFADCqzPBAUo5dWSCOHIBu49CcQgQKiBTDoXqcFAdHpsJn43BZ+PItANpKqAQkxOJE8AQy1c4+aZ1Lo5chyolo0/yJ5bdKQac+9+jgeN+YdHMWy+moL+ETzmNDBaA0wDn3LTiP1U4Vb0Edi8lTq9AmkeQdDeD22Egzcbgkg24VAanxCBTBlnhwuPVeEOdnbz+xiBKebza9JZ+Gw0NBDX9V7H/zhsagooKakkFlaBYd+vlRMb1xCOmkTybDekcghjgpplKJawMVCIcVtN8/PkMvhwOlQs4ZA6n3RROu8mjPYR+sstO6j+WONPFw2Lxsp8P9HDxtS84vjINqPbE5yk3DKeqdK5Iw1nEK0bDxXLhFE4iMbAY8+VNpCieahX9HHa7EE47Z0ZQyEf3KWiqFTB6xEpI7EG8/OrWVIJ5/CbqhNS+GerXxujR4oRpHafMBW5MdhFkB+c7S9QlJReAESqIahOCxakUaCToqtMTZogsB+XP0T8u+4h/nmC+YQAn+8c6UOQ0iBOAyivS6HDb7kFXOIss52ZhKkcPc/TVJ9vMbvYnUPoSWbbsgDg+36J/FMQAfelN+L9M/Rv3b16ZKgkF8uVn3DN9pSID6N6uI34g+bHRzpfCTNSQmppQ6gbPkvjnafA/DuDT1DBwa+8gnZrfOJbYqa3XG/UX8farqZQg9WN5uYxp06w86Ev/T+K/TDM8J14t7vu187VN+v8AsvMHfzL/od0AAAAASUVORK5CYII=";

  const t = (key, ...subs) =>
    ext.i18n.getMessage(key, subs) || (FALLBACK[key] || key).replace(/\$(\d)/g, (_, n) => subs[n - 1] ?? "");
  const FALLBACK = {
    video_download: "Download video",
    video_more: "More options",
    video_hide_here: "Hide on this video",
    video_settings: "Button settings...",
    video_sent: "Sent to Mister Download Manager",
    video_off: "Off on this site",
    video_drm: "Protected video",
    video_cant_save: "can't be saved",
    video_unnamed: "Can't tell which video this is: open its own page and try there",
    video_open_post: "Open the post to download it",
    video_open_post_button: "Open post",
    video_drag_dots: "Drag the dots to move it to another corner, or outside the video",
    video_tip: "Download $1",
    video_tip_best: "Download the best quality",
    video_sending: "Sending to MDM...",
    video_added: "Added to MDM",
    video_show: "Show",
    video_no_answer: "MDM didn't answer",
    video_get_mdm: "Get MDM",
    video_retry: "Retry",
    video_turn_on: "Turn on",
    video_best: "best",
    video_original: "original",
    video_compatible: "Most compatible",
    video_download_best: "Download best",
    video_all_qualities: "All qualities and subtitles...",
    video_part: "Download a part from here...",
    video_subs_only: "Subtitles only",
    video_thumb_only: "Thumbnail only",
    video_looking: "Looking up the qualities…",
    video_no_choices: "No video to download here",
    video_playlist: "A list of videos: choose them in Mister Download Manager",
    video_no_ytdlp: "Mister Download Manager needs yt-dlp for this video",
    video_too_long: "Looking up took too long",
    video_busy: "Mister Download Manager is busy with other videos",
    video_queued: "Added to the queue",
    video_failed_lookup: "Could not look it up",
    video_tab_video: "Video",
    video_tab_audio: "Audio",
    video_choice_expired: "This choice expired. Choose a quality again.",
    video_filter_all: "All",
    video_filter_audio: "Audio only",
    video_filter_silent: "Video only, no sound",
    video_filter_kind: "Show",
    video_filter_type: "File type",
    video_filter_codec: "Codec",
    video_subs: "Subtitles",
    video_sub_none: "None",
    video_home: "Put the button back in its corner",
    popup_video_hide_fullscreen: "Hide the download button in full screen",
  };
  // Sizes as the browser's language writes them.
  const lang = ext.i18n.getUILanguage?.() || undefined;
  // To the background. After the extension was updated or removed, this page's copy of the script
  // is cut off from it (calls throw at once): then it takes itself away.
  const send = (m) => {
    try {
      if (!ext.runtime?.id) throw new Error("gone");
      return ext.runtime.sendMessage(m).catch(() => ({ ok: false }));
    } catch {
      teardown();
      return Promise.resolve({ ok: false, gone: true });
    }
  };
  // The site: a frame its page wrote itself (about:blank, about:srcdoc) has no host name of its
  // own, it is its page's (its origin's).
  const host =
    location.hostname ||
    (() => {
      try {
        return new URL(globalThis.origin).hostname;
      } catch {
        return "";
      }
    })();
  // The address the app looks the video up by — the video's, not the page's. Most pages that play
  // a video are not the video's page: YouTube's home, a search, a channel or a playlist carries a
  // list in its address ("recommended", the results, the channel's videos), and yt-dlp reads such
  // an address as the list, so the app offered the whole feed instead of the video the button was
  // on. A watch page opened from a mix or a playlist has the same problem one level down
  // (…&list=…&index=…): its own page is watch?v=<id>, and nothing else.
  //
  // Null when the page plays a video but its DOM doesn't name it: YouTube's channel masthead player
  // has no video-id attribute, no link to the video inside the player and a blob: source. The page
  // itself never goes to the app then (a channel is a whole list to yt-dlp): the background asks
  // the player what it plays, in the page's own world (background.js playingVideo), and this
  // answer is only what it falls back on.
  //
  // Elsewhere the same, generalised (#689, #643): a video in a feed (LinkedIn's, Facebook's, X's,
  // Reddit's…) sits in the post it belongs to, and that post names its own address (its
  // permalink, its timestamp link, the post id the page gives it); `ownAddress` finds it the way
  // a person would. Null there too when nothing names it: a feed's address is never the video's.
  //
  // ---- the video's own address: from here to its end mark, run as is on saved pages by
  // tools/extension/test.mjs (only `location`, `document` and the elements' parentElement,
  // parentNode.host, localName, getAttribute, querySelector(All) with simple selectors).
  function videoPage(v) {
    const watch = (id) =>
      /^[\w-]+$/.test(id || "") ? `https://www.youtube.com/watch?v=${id}` : null;
    // A YouTube player embedded in this page, under a layer of the page's own (#1965).
    const embedded = embeddedYouTube(v);
    if (embedded) return embedded;
    try {
      const url = new URL(location.href);
      const name = url.hostname.replace(/^(www|m|music)\./, "");
      if (name === "youtu.be") {
        const id = url.pathname.split("/")[1];
        if (watch(id)) return `https://youtu.be/${id}`;
      }
      if (name === "youtube.com" || name === "youtube-nocookie.com") {
        // An embed's own page is the video's (…/embed/<id>).
        if (url.pathname.startsWith("/embed/")) {
          const id = watch(url.pathname.split("/")[2]);
          if (id) return id;
        }
        // A Short's or a live stream's own page (/shorts/<id>, /live/<id>). yt-dlp reads these as
        // the same one video as watch?v=<id>.
        const [, kind, pathId] = url.pathname.split("/");
        if (kind === "shorts" || kind === "live") {
          const id = watch(pathId);
          if (id) return id;
        }
        // The page is this video's own: a watch page, with or without a list on it.
        const own = watch(url.searchParams.get("v"));
        if (own && url.pathname.startsWith("/watch")) return own;
        const shown = watch(document.querySelector("ytd-watch-flexy")?.getAttribute("video-id"));
        if (shown && url.pathname.startsWith("/watch")) return shown;
        const player = watch(document.querySelector("#movie_player")?.getAttribute("video-id"));
        if (player) return player;
        // A player inside the card it belongs to (a feed, a search, a playlist): the card links to
        // the video. Only a container that names exactly one video counts — walking on into the
        // page's column would find some other card's link and send the wrong video, which is worse
        // than sending none.
        for (let node = v, i = 0; node && i < 12; i += 1, node = node.parentElement) {
          const ids = new Set();
          for (const a of node.querySelectorAll?.('a[href*="/watch?"], a[href*="youtu.be/"]') || []) {
            const link = new URL(a.href, location.href);
            const id = link.hostname.endsWith("youtu.be")
              ? link.pathname.split("/")[1]
              : link.searchParams.get("v");
            if (watch(id)) ids.add(id);
          }
          if (ids.size === 1) return watch([...ids][0]);
          if (ids.size > 1) break;
        }
        // A page that plays a video and names none: not the video's page, so not the app's.
        return null;
      }
      return ownAddress(v, url);
    } catch {
      // Not an address this page can reason about: its own follows.
    }
    return location.href;
  }

  // ---- the qualities: the app looks the video up (yt-dlp), the user picks one here ------------
  // How long a lookup is followed, from the click.
  const LOOKUP_MS = 60000;

  // The wait before asking how a lookup is going: 100 ms before the first question. An app that
  // held the last question while it looked (a newer one, up to ~1.5 s: `took` ms of HELD_MS or
  // more) is asked again at once (50 ms), so the answer reaches the page as soon as it is ready.
  // One that answers at once (an older one) is asked as seldom as ever: the old backoff's target
  // (1 s, a little longer each time, 2 s at most) less the time the question took, 50 ms at least.
  function pollDelay(n, took) {
    const HELD_MS = 1000;
    if (n <= 0) return 100;
    const spent = Number.isFinite(took) ? Math.max(0, took) : 0;
    if (spent >= HELD_MS) return 50;
    const target = Math.min(2000, Math.round(1000 * 1.25 ** n));
    return Math.max(50, Math.round(target - spent));
  }

  // A size as the browser's language writes it ("178.8 MB"); "" when unknown.
  function sizeText(bytes, lang) {
    const n = Number(bytes);
    if (!Number.isFinite(n) || n <= 0) return "";
    const units = [["gigabyte", 2 ** 30], ["megabyte", 2 ** 20], ["kilobyte", 2 ** 10]];
    const [unit, per] = units.find(([, u]) => n >= u) || ["byte", 1];
    try {
      return new Intl.NumberFormat(lang, { style: "unit", unit, unitDisplay: "short", maximumFractionDigits: 1 }).format(n / per);
    } catch {
      return `${(n / per).toFixed(1)} ${unit}`;
    }
  }

  // A quality's size: exactly the bytes of the streams it downloads, or "~" before one the app
  // only estimates (`approx`, #801: "~532 MB"); "" when unknown.
  function choiceSize(c, lang) {
    const size = sizeText(c && c.size, lang);
    return size && c.approx === true ? `~${size}` : size;
  }

  // What a quality's row says: the app's name for it (in the app's language) and its size. Only
  // ever set as text, never as markup.
  function rowText(choice, lang) {
    const c = choice && typeof choice === "object" ? choice : {};
    return { name: String(c.label ?? "").slice(0, 200), size: choiceSize(c, lang) };
  }

  // Which of the app's qualities go in which tab: `choice.audio === true` is sound only,
  // `choice.silent === true` the picture without its sound (#1735, a newer app's, asked for),
  // anything else (an app that doesn't say, an older one) is video. Tabs only when the video and
  // the sound are both there; otherwise one list (`all`) in the app's order. Every number is the
  // quality's place in the app's own list (what a pick sends), never its place in a tab.
  function groupChoices(choices, max) {
    const list = Array.isArray(choices) ? choices.slice(0, Math.max(0, Number.isFinite(max) ? max : 100)) : [];
    const video = [];
    const audio = [];
    const silent = [];
    list.forEach((c, i) => (c && typeof c === "object" && c.silent === true ? silent : c && typeof c === "object" && c.audio === true ? audio : video).push(i));
    return {
      tabbed: video.length > 0 && audio.length > 0,
      video,
      audio,
      silent,
      all: list.map((_, i) => i),
      start: video.length || !audio.length ? "video" : "audio",
    };
  }

  // Follows a lookup the app is running, from its first answer: asks again only once the last
  // question was answered (never on a timer of its own), pollDelay later, until it is no longer
  // pending (that answer, with its token), the minute is up ({state: "late"}) or it is no longer
  // wanted (null: the menu closed, the video or the page changed). `ask(token, ms)`: the
  // background's answer, or {late: true} after `ms`; `sleep(ms)` may end early when dropped.
  async function followLookup(first, { ask, alive, sleep, now, end }) {
    let s = first;
    let token = "";
    let took = 0;
    for (let n = 0; ; n += 1) {
      if (!alive()) return null;
      if (!s || typeof s !== "object") return { state: "gone" };
      if (typeof s.token === "string" && s.token) token = s.token;
      if (s.state !== "pending") return { ...s, token };
      if (!token) return { state: "gone" };
      const left = end - now();
      if (left <= 0) return { state: "late" };
      await sleep(Math.min(pollDelay(n, took), left));
      if (!alive()) return null;
      if (end - now() <= 0) return { state: "late" };
      const asked = now();
      const r = await ask(token, end - asked);
      took = now() - asked;
      if (!alive() || !r || r.gone) return null;
      if (r.late) return { state: "late" };
      // Another MDM chosen meanwhile: the window, as for a click.
      s = r.fallback ? { state: "use-window" } : r.lookup;
    }
  }

  // The background's answer to a lookup or to a choice, as a lookup's state: null when there is
  // nothing to show (the extension gone); "late" past the minute, "unnamed" for a video it can't
  // tell, "feed" for a video in a feed no post names (#689), and "use-window" for no lookups here
  // (another MDM, an older one) or an answer that isn't one.
  function replyState(r) {
    if (r && r.gone) return null;
    if (r && r.late) return { state: "late" };
    if (r && (r.why === "unnamed" || r.why === "feed")) return { state: r.why };
    if (!r || r.fallback || !r.lookup || typeof r.lookup !== "object") return { state: "use-window" };
    return r.lookup;
  }

  // Whether what the tab played is worth asking for (#1092), after a look-up's state `s`: the page
  // found nothing (a feed no post names, a failure, no qualities), not a list, nor a look-up that
  // didn't happen (busy, off, too late, another MDM) or that YouTube's player answers for.
  function playedWanted(s) {
    const state = s && typeof s === "object" ? s.state : "";
    return state === "feed" || state === "failed" || (state === "ready" && !(Array.isArray(s.choices) && s.choices.length));
  }

  // The app's word on what the look-up lacked, to show with its qualities (#852: YouTube without
  // a JavaScript runtime lists only some): its text, its link's words and the help page it
  // opens, on MDM's own site only. Null when there is none (an app older than it) or it isn't one.
  function noticeOf(s) {
    const n = s && typeof s === "object" ? s.notice : null;
    if (!n || typeof n !== "object" || typeof n.text !== "string" || !n.text.trim()) return null;
    const ok = typeof n.url === "string" && /^https:\/\/misterdownloadmanager\.com\//.test(n.url);
    const link = ok && typeof n.link === "string" && n.link.trim() ? n.link.slice(0, 100) : "";
    return { text: n.text.slice(0, 400), link, url: link ? n.url : "" };
  }

  // What a lookup's state (or replyState's) comes to, as the menu does it: "follow" it while the
  // app looks, "offer" its qualities, "say" a message in the menu (with the app's own words under
  // it), "flash" a word on the button (the menu closed), or "window": the click as it always was,
  // the app's Download video window. `t`: the texts. `picked`: the answer to a choice, which only
  // a download confirms; anything else there is the window's.
  function lookupAction(s, t, picked) {
    const state = s && typeof s === "object" && typeof s.state === "string" ? s.state : "";
    // A choice taken: downloading, in the queue, or handed to the app, which didn't say in time
    // what became of it ("sent": it will download it; the window would download it again).
    if (state === "started") return { act: "flash", kind: "ok", text: t("video_added") };
    if (state === "sent") return { act: "flash", kind: "ok", text: t("video_sent") };
    if (state === "queued") return { act: "flash", kind: "ok", text: t("video_queued") };
    if (!picked) {
      if (state === "pending") return { act: "follow" };
      if (state === "ready" && Array.isArray(s.choices) && s.choices.length) return { act: "offer" };
      if (state === "ready" || (state === "failed" && s.reason === "no-choices")) return { act: "say", text: t("video_no_choices") };
      if (state === "failed" && s.reason === "no-ytdlp") return { act: "say", text: t("video_no_ytdlp") };
      if (state === "failed") return { act: "say", text: t("video_failed_lookup"), detail: typeof s.message === "string" ? s.message : "" };
      if (state === "late") return { act: "say", text: t("video_too_long") };
      if (state === "list") return { act: "say", text: t("video_playlist") };
      if (state === "busy") return { act: "say", text: t("video_busy") };
      if (state === "off") return { act: "flash", kind: "off", text: t("video_off") };
      // "several" (#1092): more than one of what the tab played fits the video.
      if (state === "unnamed" || state === "several") return { act: "flash", kind: "warn", text: t("video_unnamed") };
      if (state === "no-story") return { act: "flash", kind: "warn", text: t("video_no_choices") };
      if (state === "feed") return { act: "flash", kind: "warn", text: t("video_open_post") };
    }
    // "use-window", "gone" (the app forgot it: restarted), a choice the app didn't take, and
    // anything newer: the window.
    return { act: "window" };
  }

  // The click's window at most once, whichever way the click comes to it (an answer that isn't a
  // lookup, the lookup's end, a choice the app didn't take, "Open in…"): true the first time for
  // `j`, the click's lookup.
  function firstWindow(j) {
    if (!j || j.windowed) return false;
    j.windowed = true;
    return true;
  }

  // The video the pointer takes the button to: the one under it (`found`), but not another than
  // its own (`shown`) while the qualities' menu is open (`picking`): the menu reaches over the
  // videos around its own (a feed's), and the pointer crosses them on its way to a row. The menu
  // still closes when its video plays something else or the page changes (tick), or on a click
  // elsewhere.
  function pointerTarget(found, shown, picking) {
    if (!found || (picking && found !== shown)) return null;
    return found;
  }

  // Up from a node: its parent, or the element whose shadow root holds it (Reddit's player keeps
  // its <video> in one).
  const upFrom = (n) => n.parentElement || (n.parentNode && n.parentNode.host) || null;

  // `href` as an address (relative to the page), or null.
  function linkTo(href) {
    try {
      return href ? new URL(href, location.href) : null;
    } catch {
      return null;
    }
  }

  // The nearest container around the video that names its post: `read(node)` gives what a
  // container names, { sure, maybe } (Maps of an id to the address it stands for), `sure` the
  // post's or the video's own ids, `maybe` weaker ones (a link that may be the post's). The
  // innermost container naming anything decides, and only when it names exactly one: one naming
  // two has taken in the next post or the page's column, and a wrong video is worse than none.
  // The walk ends at the page's column (a feed, role="feed") and at a container holding another
  // video: from there up, what it names may be that one's (a post naming nothing next to one
  // that names its own). A page that breaks a reader's expectations names nothing (never the
  // page's own address instead). `top`, when a site knows the post around the video (Facebook's
  // aria-posinset), ends the walk there instead of 16 levels up (its posts sit deeper than that).
  function nearest(v, read, top = null) {
    try {
      for (let node = v, i = 0; node && i < (top ? POST_DEPTH : 16); i += 1, node = upFrom(node)) {
        if (node.localName === "body" || node.localName === "html") break;
        if (node !== v && (node.getAttribute?.("role") === "feed" || manyVideos(node))) break;
        const { sure, maybe } = read(node);
        if (sure.size) return sure.size === 1 ? [...sure.values()][0] : null;
        if (maybe.size) return maybe.size === 1 ? [...maybe.values()][0] : null;
        if (node === top) break;
      }
    } catch {
      // Nothing named.
    }
    return null;
  }

  const decoded = (s) => {
    try {
      return decodeURIComponent(s);
    } catch {
      return s;
    }
  };

  // The links in a container (the container itself when it is one), as addresses, with whether
  // each holds a <time> (a timestamp link: a post's own permalink) and its href as written.
  function linksIn(node, sel = "a[href]") {
    const found = [];
    const own = node.localName === "a" ? [node] : [];
    for (const a of [...own, ...(node.querySelectorAll ? node.querySelectorAll(sel) : [])]) {
      const raw = a.getAttribute && a.getAttribute("href");
      const u = linkTo(raw);
      if (u && /^https?:$/.test(u.protocol)) found.push({ u, raw, time: Boolean(a.querySelector && a.querySelector("time")) });
    }
    return found;
  }

  // #1965: a YouTube player embedded in this page (its frame, …/embed/<id>) that the page covers
  // with a layer of its own: a webinar room keeps its viewers off the player's controls. The
  // pointer never reaches the frame, whose own copy of the add-on shows the button for a player
  // it can reach, so this page's copy shows it over the frame (siteVideos, videoAt). The frame's
  // address names the video: its watch address, as the frame's own copy names it. Null for
  // anything else, and for an embed that names no one video (a list's: videoseries, a channel's
  // live_stream).
  function embeddedYouTube(v) {
    if (!v || v.localName !== "iframe") return null;
    try {
      const u = new URL(v.getAttribute("src") || "", location.href);
      if (!/^(?:www\.)?youtube(?:-nocookie)?\.com$/.test(u.hostname)) return null;
      const [, kind, id] = u.pathname.split("/");
      if (kind !== "embed" || !/^[\w-]{6,32}$/.test(id || "") || id === "videoseries" || id === "live_stream") return null;
      return `https://www.youtube.com/watch?v=${id}`;
    } catch {
      return null;
    }
  }

  // The page's site without its www. or mobile host (old.reddit.com is reddit.com).
  const siteName = (host) => host.replace(/^(www|m|mobile|web|touch|old|new|sh|music|geo|player)\./, "");

  // A video's own address on this page, by site; the page's own when it is that one video's page;
  // null when the page is a feed, a list or a search and nothing names the video.
  function ownAddress(v, url) {
    const site = SITES.find((s) => s.hosts.test(siteName(url.hostname)));
    if (site) {
      // A site's own player in another page (an embed) is its video's page: its address holds
      // what the links around it may lack (a private video's key).
      if (site.embed && site.embed(url)) return location.href;
      // A site with its own way through the post (`find`), or the nearest container naming it.
      const found = site.find ? site.find(v, url) : nearest(v, (node) => site.read(node, url));
      if (found) return found;
      // The page's own, or the one video its address opens over it (Douyin's ?modal_id=).
      return site.own(url) ? location.href : (site.opened && site.opened(url)) || null;
    }
    // Any other site: a player embedded in another page (its own frame), or the one video of its
    // page, is its video's own page, as before.
    if (framed() || (!inFeed(v) && document.querySelectorAll?.("video").length <= 1)) return location.href;
    // A page of many videos: the post around this one, when one names it; else the page in
    // general (an article with two players is still theirs to yt-dlp), but never a feed's
    // (role="feed") or a page whose address is a feed's, a home's or a search's.
    const found = nearest(v, (node) => genericRead(node, url));
    if (found) return found;
    return inFeed(v) || FEED_PATH.test(url.pathname) ? null : location.href;
  }

  // A feed's, a home page's, a search's address: many videos, none of them the page's.
  const FEED_PATH = /^\/(?:$|home\/?$|feed|explore|search|discover|trending|popular|latest|timeline|for-?you|following|watch\/?$)/i;
  // The video sits in a feed (role="feed": Mastodon's, the accessible feeds).
  function inFeed(v) {
    for (let node = upFrom(v); node; node = upFrom(node)) if (node.getAttribute?.("role") === "feed") return true;
    return false;
  }

  // A video in a feed, a list or a home page, not on a page of its own: a post's video on
  // Facebook's, X's, LinkedIn's, Instagram's or Reddit's feed, a preview on YouTube's home. The
  // button's Automatic size is its round form there (compactFor): its words covered the post's
  // picture (feedback, 2026-11-23). The same tests as the video's own address: the big sites' own
  // pages, a feed's role, a feed's address on a page of many videos; an embedded player is the
  // video's page.
  function feedVideo(v) {
    try {
      const url = new URL(location.href);
      if (inFeed(v)) return true;
      if (framed()) return false;
      const name = siteName(url.hostname);
      if (/^(?:youtube\.com|youtube-nocookie\.com|youtu\.be)$/.test(name)) {
        return name === "youtube.com" && !/^\/(?:watch|embed\/|shorts\/|live\/|v\/)/.test(url.pathname);
      }
      const site = SITES.find((s) => s.hosts.test(name));
      if (site) return !(site.embed && site.embed(url)) && !site.own(url) && !(site.opened && site.opened(url));
      return FEED_PATH.test(url.pathname) && document.querySelectorAll("video").length > 1;
    } catch {
      return false;
    }
  }

  const framed = () => {
    try {
      return window.top !== window;
    } catch {
      return false;
    }
  };
  const manyVideos = (node) => Boolean(node.querySelectorAll && node.querySelectorAll("video").length > 1);
  // How far up a site's post container is looked for (Facebook's: 21 to 24 levels above its
  // <video> in 2026's feed), and so how far a walk bounded by it may go.
  const POST_DEPTH = 40;
  // The nearest container above the video carrying `attr` (a post's), within POST_DEPTH; null.
  function postAround(v, attr) {
    for (let node = upFrom(v), i = 1; node && i < POST_DEPTH; i += 1, node = upFrom(node)) {
      if (node.localName === "body" || node.localName === "html") break;
      if (node.getAttribute?.(attr) != null) return node;
    }
    return null;
  }

  // Any other site: a link of this site that has a post's or a video's shape, or that holds the
  // post's timestamp (Mastodon's, a forum's), and isn't the page itself.
  function genericRead(node, url) {
    const sure = new Map();
    const maybe = new Map();
    const here = `${url.origin}${url.pathname}${url.search}`;
    for (const { u, time } of linksIn(node)) {
      if (siteName(u.hostname) !== siteName(url.hostname)) continue;
      const address = `${u.origin}${u.pathname}${u.search}`;
      if (address === here) continue;
      if (time) sure.set(address, address);
      else if (/\/(?:status|statuses|videos?|watch|posts?|p|reels?|comments|clips?|v)(?:\/|\?|$)/i.test(u.pathname + (u.search ? "?" : ""))) maybe.set(address, address);
    }
    const permalink = linkTo(node.getAttribute?.("data-permalink"));
    if (permalink && siteName(permalink.hostname) === siteName(url.hostname)) sure.set(permalink.href, permalink.href);
    return { sure, maybe };
  }

  // LinkedIn's comment tools' key: base64url of a protobuf naming the post (field 1 its
  // activity, field 2 its ugcPost), whose one field is the id as a zigzag varint. [kind, id] or
  // null.
  function commentToolsUrn(key) {
    try {
      const bytes = [...atob(key.replace(/-/g, "+").replace(/_/g, "/"))].map((c) => c.charCodeAt(0));
      const kind = { 10: "activity", 18: "ugcPost" }[bytes[0]];
      if (!kind || bytes[1] !== bytes.length - 2 || bytes[2] !== 8) return null;
      let n = 0n;
      let shift = 0n;
      for (let i = 3; i < bytes.length; i += 1) {
        n |= BigInt(bytes[i] & 0x7f) << shift;
        shift += 7n;
        if (!(bytes[i] & 0x80)) {
          if (i !== bytes.length - 1 || n & 1n) return null;
          const id = String(n >> 1n);
          return /^\d{15,20}$/.test(id) ? [kind, id] : null;
        }
      }
    } catch {
      // Not such a key.
    }
    return null;
  }

  // The story tray and an entire bucket aren't one story. The last part names the card,
  // not the video it holds. Facebook also writes the padding as %3D in some links.
  function facebookStory(u) {
    if (u.protocol !== "https:" || !/^(?:(?:www|m|web|mobile|touch)\.)?facebook\.com$/.test(u.hostname)) return "";
    const m = /^\/stories\/\d+\/([^/]+)\/?$/.exec(u.pathname);
    const key = m && decoded(m[1]);
    return /^(?:Uzpf[\w+-]{6,160}={0,2}|\d{6,24})$/.test(key || "") ? key : "";
  }

  function facebookPlayerId(v, top) {
    const none = new Map();
    return nearest(v, (node) => {
      const id = node.getAttribute?.("data-video-id");
      return { sure: /^\d{6,}$/.test(id || "") ? new Map([[id, id]]) : none, maybe: none };
    }, top);
  }

  // The big sites with feeds: what names a post in their pages, the address yt-dlp reads it by
  // (its extractors' own address shapes), and their pages that are one video's own.
  const SITES = [
    {
      // A post's container carries its URN (data-urn, data-id); its links name it too. yt-dlp's
      // LinkedIn extractor reads /feed/update/urn:li:activity:<id>/ (and /posts/…); a post known
      // only by its ugcPost URN goes as /feed/update/urn:li:ugcPost:<id>/, the same public page,
      // where yt-dlp's generic reader finds the video.
      //
      // LinkedIn's feed since 2026 (its server-driven app: role="listitem" posts in a
      // data-testid="mainFeed" list) names a post nowhere near its video, only in the keys of
      // the post's parts (componentkey): its comments' URNs (urn:li:comment:(activity:<id>,…)),
      // its text's translation key (…userGeneratedContentId=<id>…, its ugcPost), and its comment
      // tools' key, <base64>-replaceableCommentTools, a protobuf of the post's URN (field 1 its
      // activity, field 2 its ugcPost, the id zigzag-encoded). Checked against a signed-in feed:
      // each decodes to the post its comments name, and each ugcPost's page plays the video.
      hosts: /^linkedin\.com$/,
      embed: (u) => /^\/embed\//.test(u.pathname),
      read(node) {
        const sure = new Map();
        const maybe = new Map();
        const post = (kind, id) =>
          (kind === "activity" ? sure : maybe).set(`${kind}:${id}`, `https://www.linkedin.com/feed/update/urn:li:${kind}:${id}/`);
        const add = (s) => {
          s = String(s || "");
          for (const m of s.matchAll(/urn:li:(?:comment:\()?(activity|ugcPost|share):(\d{6,})/g)) post(m[1], m[2]);
          for (const m of s.matchAll(/\b(userGeneratedContent|share|activity)Id=(\d{6,})/g)) post(m[1] === "userGeneratedContent" ? "ugcPost" : m[1], m[2]);
          // A post's public address: /posts/<who>_<words>-activity-<id>-<four>.
          const p = /\/posts\/[^/?#]*-(activity|ugcPost)-(\d{6,})-\w{4}/.exec(s);
          if (p) post(p[1], p[2]);
          const k = /^([\w-]{12,40})-replaceableCommentTools/.exec(s);
          const urn = k && commentToolsUrn(k[1]);
          if (urn) post(urn[0], urn[1]);
        };
        // The container's own attributes, whatever their names (the page renames them), and its
        // insides' known ones.
        for (const a of node.attributes || []) add(a.value);
        for (const el of node.querySelectorAll?.("[data-urn], [data-id], [data-activity-urn], [data-entity-urn], [componentkey]") || []) {
          for (const a of ["data-urn", "data-id", "data-activity-urn", "data-entity-urn", "componentkey"]) add(el.getAttribute?.(a));
        }
        for (const { u } of linksIn(node)) if (/linkedin\.com$/.test(u.hostname)) add(decoded(u.pathname));
        return { sure, maybe };
      },
      own: (u) => /^\/(?:feed\/update\/urn:li:|posts\/|embed\/feed\/update\/|events\/|learning\/)/.test(u.pathname),
    },
    {
      // The id its player's wrapper carries (data-video-id, about ten levels above the <video>,
      // there before it plays) names the video in every ordinary feed post: the nearest one up
      // decides, sent as /reel/<id>/ (the address Facebook's own timestamp link takes for it on
      // hover; yt-dlp reads it as watch?v=<id>, the same video, a reel's or not). Else the video's
      // own links in its post (a reel, a watch page, a page's video; fb.watch short links as they
      // are, they lead to the video's page), and last the post's permalink. The walk ends at the
      // post (aria-posinset, 21 to 24 levels above the <video>), not 16 levels up. The feed's
      // timestamp links are placeholders (?__cft__…, the path "/") until hovered or focused, and
      // a comment's timestamp (/reel/<id>/?comment_id=…) may name another video: neither counts.
      // A sponsored post's player names nothing: nothing goes.
      hosts: /^(?:[\w-]+\.)?facebook\.com$/,
      embed: (u) => /^\/plugins\/video\.php$/.test(u.pathname),
      find(v, url) {
        // A story may link to a different post. Resolve its own attachment on the click.
        if (facebookStory(url)) return null;
        const top = postAround(v, "aria-posinset");
        const none = new Map();
        const id = facebookPlayerId(v, top);
        if (id) return `https://www.facebook.com/reel/${id}/`;
        return (
          nearest(v, (node) => ({ sure: this.read(node).sure, maybe: none }), top) ||
          nearest(v, (node) => ({ sure: none, maybe: this.read(node).maybe }), top)
        );
      },
      read(node) {
        const sure = new Map();
        const maybe = new Map();
        // One address per video: the first form found keeps it.
        const add = (id, address) => sure.has(`v:${id}`) || sure.set(`v:${id}`, address);
        const video = (id) => add(id, `https://www.facebook.com/watch/?v=${id}`);
        const reel = (id) => add(id, `https://www.facebook.com/reel/${id}/`);
        const id = node.getAttribute?.("data-video-id");
        if (/^\d{6,}$/.test(id || "")) reel(id);
        for (const el of node.querySelectorAll?.("[data-video-id]") || []) {
          const d = el.getAttribute("data-video-id");
          if (/^\d{6,}$/.test(d || "")) reel(d);
        }
        for (const { u, raw } of linksIn(node)) {
          // A placeholder (the feed's links before hover or focus: the page's own address with a
          // query, or the home page), or a comment's link.
          if (/^(?:[?#]|$)/.test(raw || "") || u.pathname === "/" || u.searchParams.has("comment_id")) continue;
          if (u.hostname === "fb.watch") {
            const code = u.pathname.split("/")[1];
            if (/^\w+$/.test(code || "")) sure.set(`w:${code}`, `https://fb.watch/${code}/`);
            continue;
          }
          if (!/(^|\.)facebook\.com$/.test(u.hostname)) continue;
          const p = u.pathname;
          let m;
          if ((m = /^\/reel\/(\d+)/.exec(p))) reel(m[1]);
          else if (/^\/watch\/?$/.test(p) && /^\d+$/.test(u.searchParams.get("v") || "")) video(u.searchParams.get("v"));
          else if (/^\/video\.php$/.test(p) && /^\d+$/.test(u.searchParams.get("v") || "")) video(u.searchParams.get("v"));
          else if ((m = /^\/[^/]+\/videos\/(?:[^/]+\/)?(\d+)/.exec(p))) video(m[1]);
          else if ((m = /^\/([^/]+)\/posts\/(pfbid\w+|\d+)/.exec(p))) maybe.set(`p:${m[2]}`, `https://www.facebook.com/${m[1]}/posts/${m[2]}`);
          else if ((m = /^\/groups\/([^/]+)\/(?:permalink|posts)\/(\d+)/.exec(p))) maybe.set(`p:${m[2]}`, `https://www.facebook.com/groups/${m[1]}/posts/${m[2]}/`);
          else if (/^\/(?:permalink|story)\.php$/.test(p) && /^(?:pfbid\w+|\d+)$/.test(u.searchParams.get("story_fbid") || "")) {
            const story = u.searchParams.get("story_fbid");
            const owner = u.searchParams.get("id");
            maybe.set(`p:${story}`, `https://www.facebook.com/permalink.php?story_fbid=${story}${/^\d+$/.test(owner || "") ? `&id=${owner}` : ""}`);
          }
        }
        return { sure, maybe };
      },
      own: (u) =>
        Boolean(facebookStory(u)) ||
        (/^\/(?:reel\/\d|watch\/?$|video\.php$|[^/]+\/videos\/|[^/]+\/posts\/|permalink\.php$|story\.php$|groups\/[^/]+\/(?:permalink|posts)\/|plugins\/video\.php$|share\/[vrp]\/)/.test(u.pathname) &&
          (!/^\/watch\/?$/.test(u.pathname) || /^\d+$/.test(u.searchParams.get("v") || ""))),
    },
    {
      // A post's timestamp links to it (/<user>/status/<id>); other status links (a quoted post,
      // its photos and its analytics) count only when there is no timestamp.
      hosts: /^(?:x|twitter)\.com$/,
      read(node) {
        const sure = new Map();
        const maybe = new Map();
        for (const { u, time } of linksIn(node, 'a[href*="/status/"]')) {
          const m = /^\/(\w{1,15}|i\/web)\/status\/(\d+)/.exec(u.pathname);
          if (!m || !/(^|\.)(?:x|twitter)\.com$/.test(u.hostname)) continue;
          (time ? sure : maybe).set(m[2], `${location.origin}/${m[1]}/status/${m[2]}`);
        }
        return { sure, maybe };
      },
      own: (u) => /^\/(?:\w{1,15}|i\/web)\/status\/\d+|^\/i\/(?:broadcasts|spaces)\//.test(u.pathname),
    },
    {
      // A post's links (/p/<code>/, a reel's /reel/<code>/): its timestamp, its comments.
      hosts: /^instagram\.com$/,
      embed: (u) => /\/embed\/?$/.test(u.pathname),
      read(node) {
        const sure = new Map();
        for (const { u } of linksIn(node)) {
          // Not a reel's sound (/reels/audio/<id>/, the other reels using it).
          const m = /^(?:\/[\w.]+)?\/(p|tv|reels?)\/(?!audio\/)([\w-]{5,})/.exec(u.pathname);
          if (!m || !/instagram\.com$/.test(u.hostname)) continue;
          sure.set(m[2], `https://www.instagram.com/${m[1] === "tv" ? "p" : m[1].replace(/s$/, "")}/${m[2]}/`);
        }
        return { sure, maybe: new Map() };
      },
      own: (u) => /^(?:\/[\w.]+)?\/(?:p|tv|reels?)\/[\w-]{5,}|^\/stories\/[^/]+\/\d/.test(u.pathname),
    },
    {
      // A post (shreddit-post, old Reddit's .thing) names its permalink in its attributes; its
      // links (title, comments) name the same /comments/<id>/.
      hosts: /^reddit\.com$/,
      read(node) {
        const sure = new Map();
        const add = (s) => {
          const m = /^(\/(?:r|u|user)\/[^/]+)?\/comments\/(\w+)/.exec(linkTo(s)?.pathname || "");
          if (m) sure.set(m[2], `${location.origin}${m[1] || ""}/comments/${m[2]}/`);
        };
        add(node.getAttribute?.("permalink"));
        add(node.getAttribute?.("data-permalink"));
        for (const el of node.querySelectorAll?.("[permalink], [data-permalink]") || []) {
          add(el.getAttribute("permalink"));
          add(el.getAttribute("data-permalink"));
        }
        for (const { u } of linksIn(node, 'a[href*="/comments/"]')) if (/reddit\.com$/.test(u.hostname)) add(u.href);
        return { sure, maybe: new Map() };
      },
      own: (u) => /\/comments\/\w+|^\/r\/[^/]+\/s\/\w+/.test(u.pathname),
    },
    {
      // A video's link (/@<user>/video/<id>); else its player's id (xgwrapper-<n>-<id>), sent in
      // yt-dlp's own form for a video whose author isn't known (/@_/video/<id>).
      hosts: /^tiktok\.com$/,
      embed: (u) => /^\/embed\//.test(u.pathname),
      read(node) {
        const sure = new Map();
        for (const { u } of linksIn(node, 'a[href*="/video/"]')) {
          const m = /^\/@([\w.-]+)\/video\/(\d+)/.exec(u.pathname);
          if (m && /tiktok\.com$/.test(u.hostname)) sure.set(m[2], `https://www.tiktok.com/@${m[1]}/video/${m[2]}`);
        }
        if (!sure.size) {
          for (const el of [node, ...(node.querySelectorAll?.('[id^="xgwrapper-"]') || [])]) {
            const m = /^xgwrapper-\d+-(\d{15,})$/.exec(el.getAttribute?.("id") || "");
            if (m) sure.set(m[1], `https://www.tiktok.com/@_/video/${m[1]}`);
          }
        }
        return { sure, maybe: new Map() };
      },
      own: (u) => /^\/@[\w.-]+\/(?:video|photo)\/\d+|^\/embed\//.test(u.pathname),
    },
    {
      // A clip's links: vimeo.com/<id> (with an unlisted video's hash), in a channel, a group, a
      // showcase.
      hosts: /^(?:player\.)?vimeo\.com$/,
      embed: (u) => u.hostname.startsWith("player."),
      read(node) {
        const sure = new Map();
        for (const { u } of linksIn(node)) {
          if (!/(^|\.)vimeo\.com$/.test(u.hostname)) continue;
          const m = /^(?:\/video|\/channels\/[^/]+|\/groups\/[^/]+\/videos|\/showcase\/[^/]+\/video)?\/(\d{4,})(\/[\da-f]{10})?\/?$/.exec(u.pathname);
          if (m) sure.set(m[1], `https://vimeo.com/${m[1]}${m[2] || ""}`);
        }
        return { sure, maybe: new Map() };
      },
      own: (u) =>
        u.hostname.startsWith("player.") ||
        /^(?:\/channels\/[^/]+|\/groups\/[^/]+\/videos|\/showcase\/[^/]+\/video|\/[^/]+\/review)?\/\d{4,}|^\/ondemand\//.test(u.pathname),
    },
    {
      hosts: /^(?:geo\.)?dailymotion\.com$/,
      embed: (u) => u.hostname.startsWith("geo.") || /^\/(?:embed|player)\b/.test(u.pathname),
      read(node) {
        const sure = new Map();
        for (const { u } of linksIn(node, 'a[href*="/video/"]')) {
          const m = /^\/(?:embed\/)?video\/([a-z0-9]+)/i.exec(u.pathname);
          if (m && /dailymotion\.com$/.test(u.hostname)) sure.set(m[1], `https://www.dailymotion.com/video/${m[1]}`);
        }
        return { sure, maybe: new Map() };
      },
      own: (u) => u.hostname.startsWith("geo.") || /^\/(?:embed\/)?video\/[a-z0-9]+|^\/player/i.test(u.pathname),
    },
    {
      // #1092: a post's slide in the feed carries its id (data-e2e-vid, the aweme id), which
      // yt-dlp's Douyin extractor reads as /video/<id>; a profile's, a search's or a collection's
      // page names the video it opened over itself (?modal_id=<id>).
      hosts: /^douyin\.com$/,
      read(node) {
        const sure = new Map();
        const id = node.getAttribute?.("data-e2e-vid");
        if (/^\d{15,22}$/.test(id || "")) sure.set(id, `https://www.douyin.com/video/${id}`);
        return { sure, maybe: new Map() };
      },
      own: (u) => /^\/(?:video|note)\/\d{15,22}(?:[/?#]|$)/.test(u.pathname),
      opened: (u) => (/^\d{15,22}$/.test(u.searchParams.get("modal_id") || "") ? `https://www.douyin.com/video/${u.searchParams.get("modal_id")}` : null),
    },
    {
      // Google Drive videos played in shared folders or direct preview (#758).
      // The stream's own driveid/docid query parameter names the file; otherwise,
      // fallback to links or iframes inside the preview dialog that holds the player.
      hosts: /^(?:drive|docs)\.google\.com$/,
      embed: (u) => /^\/(?:u\/\d+\/)?file\/d\/[\w-]{25,}\/preview\b/.test(u.pathname),
      read(node, url) {
        const sure = new Map();
        const maybe = new Map();
        const file = (id, targetMap = sure) => {
          if (!/^[\w-]{25,}$/.test(id || "")) return;
          const user = /^\/drive\/(u\/\d+)\//.exec(url.pathname) || /^\/(u\/\d+)\//.exec(url.pathname);
          const prefix = user ? `/${user[1]}` : "";
          targetMap.set(id, `https://drive.google.com${prefix}/file/d/${id}/view`);
        };

        // 1. Take the playing <video>'s own driveid or docid first and stop there.
        if (node.localName === "video") {
          const src = node.currentSrc || (node.getAttribute && node.getAttribute("src")) || "";
          const m = /[?&](?:driveid|docid)=([\w-]{25,})/.exec(src);
          if (m) {
            file(m[1], sure);
            return { sure, maybe };
          }
        }

        // An iframe or embed directly playing the video (e.g. YouTube embed player on Drive).
        if (node.localName === "iframe" || node.localName === "embed") {
          const src = (node.getAttribute && node.getAttribute("src")) || "";
          let m = /\/file\/d\/([\w-]{25,})/.exec(src) || /[?&](?:id|driveid|docid)=([\w-]{25,})/.exec(src);
          if (m && /^[\w-]{25,}$/.test(m[1])) {
            file(m[1], sure);
            return { sure, maybe };
          }
        }

        // A player container element directly carrying data-doc-id (used by Google Drive viewer
        // in both signed-in and signed-out states) or data-id for this file.
        const docId = (node.getAttribute && (node.getAttribute("data-doc-id") || node.getAttribute("data-id"))) || "";
        if (/^[\w-]{25,}$/.test(docId) && !docId.startsWith("ucc-") && docId !== "_gd") {
          file(docId, sure);
          return { sure, maybe };
        }

        // 2. Fall back to links or iframes only inside the preview dialog that holds the player
        // (not the folder list), and never to generic data-* attributes.
        const isDialog =
          (node.getAttribute && node.getAttribute("role") === "dialog") ||
          (node.getAttribute && node.getAttribute("aria-modal") === "true") ||
          /\b(?:preview-dialog|modal|dialog)\b/i.test((node.getAttribute && node.getAttribute("class")) || "");

        if (isDialog) {
          const candidates = new Set();
          for (const { u } of linksIn(node)) {
            if (!/(^|\.)(?:drive|docs)\.google\.com$/.test(u.hostname)) continue;
            let m = /^\/(?:u\/\d+\/)?file\/d\/([\w-]{25,})/.exec(u.pathname);
            if (m) candidates.add(m[1]);
            else if (/^\/(?:u\/\d+\/)?(?:uc|open)$/.test(u.pathname)) {
              const id = u.searchParams.get("id");
              if (id && /^[\w-]{25,}$/.test(id)) candidates.add(id);
            }
          }
          for (const el of node.querySelectorAll ? node.querySelectorAll("iframe, embed") : []) {
            const src = (el.getAttribute && el.getAttribute("src")) || "";
            let m = /\/file\/d\/([\w-]{25,})/.exec(src) || /[?&](?:id|driveid|docid)=([\w-]{25,})/.exec(src);
            if (m && /^[\w-]{25,}$/.test(m[1])) candidates.add(m[1]);
          }
          for (const el of node.querySelectorAll ? node.querySelectorAll("[data-doc-id]") : []) {
            const id = el.getAttribute && el.getAttribute("data-doc-id");
            if (id && /^[\w-]{25,}$/.test(id)) candidates.add(id);
          }

          // 3. With more than one candidate left, return them as maybe, not sure.
          if (candidates.size === 1) {
            file([...candidates][0], sure);
          } else if (candidates.size > 1) {
            for (const id of candidates) file(id, maybe);
          }
        }

        // 4. Same-origin top window fallback: in Google Drive viewer iframe, inspect top frame's selected row.
        if (!sure.size && !maybe.size && typeof window !== "undefined" && window !== window.top) {
          try {
            const topDoc = window.top.document;
            const sel = topDoc?.querySelector?.('[role="row"][aria-selected="true"][data-id], [data-id][aria-selected="true"]');
            const id = sel?.getAttribute?.("data-id");
            if (id && /^[\w-]{25,}$/.test(id)) file(id, sure);
          } catch {
            // Cross-origin top window.
          }
        }

        return { sure, maybe };
      },
      own: (u) =>
        /^\/(?:u\/\d+\/)?file\/d\/[\w-]{25,}/.test(u.pathname) ||
        (/^\/(?:u\/\d+\/)?(?:uc|open)$/.test(u.pathname) && /^[\w-]{25,}$/.test(u.searchParams.get("id") || "")),
    },
  ];

  // A short muted loop without controls (CLIP_S): a moving picture, an animated picture or a
  // page's background, not something to save. Not where the page's site names the video: as the
  // page's own (a reel on its own page: Instagram plays it muted at first and looping, often
  // under CLIP_S, and its button was missing there), or as a post's (the post around it in a
  // feed). Kept a moment per video: the pointer asks it every frame.
  const namedSeen = new WeakMap();
  function decorative(v) {
    if (!v.muted || !v.loop || v.controls || v.duration > CLIP_S) return false;
    const seen = namedSeen.get(v);
    if (seen && seen.href === location.href && Date.now() - seen.t < 1000) return !seen.named;
    let named = false;
    try {
      const url = new URL(location.href);
      const name = siteName(url.hostname);
      if (/^(?:youtube\.com|youtube-nocookie\.com|youtu\.be)$/.test(name)) named = !feedVideo(v);
      else if (SITES.some((s) => s.hosts.test(name))) named = Boolean(ownAddress(v, url));
    } catch {
      named = false;
    }
    namedSeen.set(v, { href: location.href, t: Date.now(), named });
    return !named;
  }
  // ---- the video's own address: end.

  // ---- the button's words (its chip, its tip, the menu's rows): plain functions, run as they are
  // by tools/extension/test.mjs. A quality is one of the app's choices (`label`, `ext`, `size`,
  // `audio`, and from a newer app `height`, `fps`, `kbps`, then `codec`, `range`, `approx`); the
  // video's own plain file is {file: true, height, ext}.

  // A quality's short name: 4K and 8K as people say them, else the picture's height, the sound,
  // or the app's own label (a file known only by its type).
  function qualityName(c, t) {
    if (!c || typeof c !== "object") return "";
    if (c.audio === true) return t("video_tab_audio");
    const h = Number(c.height) || 0;
    if (h >= 4000) return "8K";
    if (h >= 2000) return "4K";
    if (h > 0) return `${h}p`;
    if (c.file) return String(c.ext || "").toUpperCase();
    return String(c.label ?? "").slice(0, 200);
  }

  // What else the menu says of a quality: the file it makes, its picture's codec, its frame rate
  // and its range (#755, #1465: "MP4 · VP9 · 60 fps · HDR", as the app's window says it), its
  // sound's bitrate. Both the type and the codec: every merged video is an MP4, whatever its
  // picture. An older app's choice (no height) says it all in its label: nothing more. `brief`:
  // the type and the codec only. A video whose sound comes in several languages (#1961) says
  // each row's, in the app's words ("Deutsch · German", "English, original").
  function qualityMeta(c, t, brief = false) {
    if (!c || typeof c !== "object") return "";
    const language = !brief && typeof c.language === "string" ? c.language.trim().slice(0, 60) : "";
    // The sound's rows say what they are in their label; their bitrate when the app says it.
    // (fps, kbps, codecs and HDR are the same in every language.)
    if (c.audio === true) {
      const kbps = Number(c.kbps) > 0 ? `${Math.round(c.kbps)} kbps` : "";
      return [kbps, language].filter(Boolean).join(" · ");
    }
    if (!c.height && !c.file) return "";
    // #1439: the H.264 picture with AAC sound, in an MP4 that plays everywhere, says so instead
    // (the app's whole name for it, "Most compatible (H.264 + AAC) · 1080p", is the line's tip).
    if (c.compatible === true) return [t("video_compatible"), language].filter(Boolean).join(" · ");
    const word = (x) => (typeof x === "string" ? x.trim().slice(0, 24) : "");
    const codec = word(c.codec);
    const ext = String(c.ext || "").toUpperCase();
    const parts = [ext, codec];
    if (!brief && Number(c.fps) > 0) parts.push(`${Math.round(c.fps)} fps`);
    if (!brief) parts.push(word(c.range));
    parts.push(language);
    return parts.filter(Boolean).join(" · ");
  }

  // A quality's whole name, as the app's window says it (#1465): "1080p MP4 · AV1 · 60 fps";
  // `brief`, its name, type and codec ("1080p MP4 · AV1"); the sound's, a type's or an older
  // app's, its short name.
  function qualityWords(c, t, brief = false) {
    const name = qualityName(c, t);
    if (!c || !c.height || c.audio === true) return name;
    return [name, qualityMeta(c, t, brief)].filter(Boolean).join(" ");
  }

  // The quality one click downloads: the app's first (best) video choice, else its first; the
  // video's own plain file; none while it isn't known.
  function bestOf(look) {
    if (!look || typeof look !== "object") return null;
    if (look.file) return look;
    if (look.state !== "ready" || !Array.isArray(look.choices) || !look.choices.length) return null;
    // A video with its sound first; the picture alone (#1735) only from a list of nothing else.
    return look.choices.find((c) => c && c.audio !== true && c.silent !== true) || look.choices[0];
  }

  // The chip: what one click gets ({text, hd}), a skeleton while the look-up runs, or nothing.
  function chipFor(look, t) {
    if (look && look.state === "pending") return { skeleton: true };
    const c = bestOf(look);
    const text = c && (c.height || c.file || c.audio === true) ? qualityName(c, t) : "";
    return text ? { text, hd: (Number(c.height) || 0) >= 720 } : null;
  }

  // The hover tip's first line: exactly what one click downloads ("Download 1080p MP4 · AV1 ·
  // 60 fps · 412 MB").
  function tipFor(look, t, lang) {
    const c = bestOf(look);
    if (!c) return look && look.state === "pending" ? t("video_tip_best") : t("video_download");
    const what = qualityWords(c, t);
    const size = choiceSize(c, lang);
    return t("video_tip", size ? `${what} · ${size}` : what);
  }

  // A length as players show it: 9:56, 1:02:03; "" when unknown.
  function durationText(s) {
    const n = Math.round(Number(s));
    if (!(n > 0)) return "";
    const h = Math.floor(n / 3600);
    const m = Math.floor((n % 3600) / 60);
    const sec = String(n % 60).padStart(2, "0");
    return h ? `${h}:${String(m).padStart(2, "0")}:${sec}` : `${m}:${sec}`;
  }

  // The menu's header line: the video's title, its length, the site.
  function headerLine(title, seconds, site) {
    return [String(title || "").slice(0, 200), durationText(seconds), site].filter(Boolean).join(" · ");
  }

  // The item the arrows go to from `i` (of `n`; -1: none yet), around the ends; Home and End.
  function moveIn(i, n, key) {
    if (!n) return -1;
    if (key === "Home") return 0;
    if (key === "End") return n - 1;
    if (key === "ArrowDown") return i < 0 ? 0 : (i + 1) % n;
    if (key === "ArrowUp") return i < 0 ? n - 1 : (i + n - 1) % n;
    return i;
  }

  // Its words fit: a video at least 360 px wide, with room for the button's full width at its
  // edge. Else only the round button and its menu (a small video, a long language).
  function fitsWords(videoWidth, fullWidth, inset) {
    return videoWidth >= 360 && fullWidth <= videoWidth - 2 * inset;
  }
  // Options → Download panels → Button size (#1278), from the app's answer to `panel`: "compact",
  // the round button over every video; "full", its words wherever they fit (as before
  // Automatic); else "auto", the default, which an app older than Automatic says as compact:
  // false (Full was its default, so the user never chose it).
  function sizeMode(r) {
    if (r && r.compact === true) return "compact";
    if (r && r.full === true) return "full";
    return "auto";
  }
  // Options → Download panels → Button size's scale (#1923), from the app's answer to `panel`:
  // 80% (0.8), 100% (1, the default when not said) or 120% (1.2).
  function scaleFactor(r) {
    return r && r.scale === 80 ? 0.8 : r && r.scale === 120 ? 1.2 : 1;
  }
  // Whether this document or its embedding page is in DOM full screen (#670, #1923). Cross-origin
  // player frames can't read `top.document`, so they follow the top frame's `top-fullscreen` relay
  // (`parentFs`) instead of `window.fullScreen` (which is true in browser F11 too).
  function pageFullscreen(doc, win, parentFs) {
    if (Boolean(doc && (doc.fullscreenElement || doc.webkitFullscreenElement || doc.mozFullScreenElement))) return true;
    try {
      const topDoc = win && win.top && win.top !== win && win.top.document;
      if (topDoc && (topDoc.fullscreenElement || topDoc.webkitFullscreenElement || topDoc.mozFullScreenElement)) return true;
    } catch {
      return Boolean(parentFs);
    }
    return Boolean(parentFs);
  }
  // YouTube's miniplayer (#2652), the small player in the corner while one browses: the element
  // that marks it on the way up from video `v` (`up`: a node's parent, across shadow roots), as
  // YouTube's own page marks it: its player minimized (`ytp-player-minimized`) or inside its
  // miniplayer element (`ytd-miniplayer`); null when it is in neither. Never by size alone: a
  // small player of a page's own is no miniplayer, and the full player opened from it is none.
  function miniplayerOf(v, up) {
    for (let n = v, i = 0; n && i < 24; n = up(n), i += 1) {
      if (n.localName === "ytd-miniplayer") return n;
      if (n.classList && n.classList.contains("ytp-player-minimized")) return n;
    }
    return null;
  }
  // The round button (the logo, the arrow, the ✕) or the whole one (`mode`: sizeMode's): round
  // where its words don't fit, and always when Compact is chosen. Automatic keeps the words for a
  // big player only (a watch page's), and is round over a small one and in a feed (`feed`), where
  // the whole button covered too much of the post's picture.
  function compactFor(mode, videoWidth, videoHeight, fullWidth, inset, feed) {
    if (mode === "compact" || !fitsWords(videoWidth, fullWidth, inset)) return true;
    if (mode === "full") return false;
    return Boolean(feed) || videoWidth < 640 || videoHeight < 300;
  }

  // How much of it shows (#1735's feedback): "full", "faint" (there to find, over less of the
  // picture) or "gone". Full while it is wanted (`held`: the pointer on it, its menu, a drag, the
  // keyboard) and while the pointer moves over the video; faint IDLE_MS after it rests there, or
  // LEAVE_MS after it left the video (on its way to a button outside the player too); gone
  // FAINT_MS after that. `sinceMove`, `sinceOver`: ms since the pointer last moved, and was over
  // the video.
  function fadeState(held, over, sinceMove, sinceOver, idleMs, leaveMs, faintMs) {
    if (held) return "full";
    const since = over ? sinceMove - idleMs : sinceOver - leaveMs;
    if (since < 0) return "full";
    return since < faintMs ? "faint" : "gone";
  }

  // Where the open menu goes (a plain function, run as it is by tools/extension/test.mjs): `top`
  // is the button's top in the window (`viewH` high), `h` the menu's height now, `listH` its list
  // of qualities' height now and `listFull` that list's height when nothing shortens it (its
  // CSS cap). Below the button (36 px down) when it fits there whole, else above it (6 px up)
  // when it fits there; else on the side with more room, its list shortened to what fits (three
  // lines at least) and, above, never past the window's top. `list`: the list's height in px,
  // or null (as it is). Grown with its filters (#1735) and its lines since, the menu no longer
  // fit below a feed's video in the middle of a window, and above it went past the window's
  // top: "Download best" and the pictures' lines out of reach.
  function menuFit(top, h, listH, listFull, viewH, gap = 36) {
    const MARGIN = 8;
    const MIN_LIST = 84;
    const natural = h - listH + listFull;
    const below = viewH - (top + gap) - MARGIN;
    const above = top - 6 - MARGIN;
    if (natural <= below) return { top: gap, list: null };
    if (natural <= above) return { top: Math.round(-natural - 6), list: null };
    const down = below >= above;
    const list = Math.floor(Math.max(Math.min(MIN_LIST, listFull), listFull - (natural - Math.max(below, above))));
    const shown = natural - listFull + list;
    return { top: down ? gap : Math.round(Math.max(-shown - 6, MARGIN - top)), list };
  }

  // ---- the menu's filters (#1735): plain functions, run as they are by tools/extension/test.mjs.
  // A filter is { kind: "all" | "video" | "silent" | "audio", type: a file type ("MP4", "" for
  // any), codec: a picture's codec ("AV1", "" for any) }, kept per site. "silent": the picture
  // without its sound, which "All" leaves out (each of its lines is a video's line again).
  function cleanFilter(f) {
    const o = f && typeof f === "object" ? f : {};
    const word = (x, max) => (typeof x === "string" && x.length <= max && /^[\w.+ -]*$/.test(x) ? x : "");
    return {
      kind: ["video", "silent", "audio"].includes(o.kind) ? o.kind : "all",
      type: word(o.type, 10).toUpperCase(),
      codec: word(o.codec, 24),
    };
  }
  // A quality's file type and codec as the filters name them ("" when not said).
  function typeOf(c) {
    return typeof c.ext === "string" ? c.ext.trim().slice(0, 10).toUpperCase() : "";
  }
  function codecOf(c) {
    return c.audio !== true && typeof c.codec === "string" ? c.codec.trim().slice(0, 24) : "";
  }
  // Whether quality `c` is of kind `k` (cleanFilter's): "all" every one but the picture alone.
  function ofKind(c, k) {
    const silent = c.silent === true;
    if (k === "all") return !silent;
    if (k === "silent") return silent;
    return !silent && (k === "audio") === (c.audio === true);
  }
  // What the filters offer for a look-up's qualities (`choices`) with `kind` chosen: the kinds
  // when it has two or more (with the picture, the picture alone, the sound only); the file types
  // and the codecs that kind's qualities come in, where they differ (none when every one is an
  // MP4, or no codec is said); the codecs only for pictures (a list with sound only lines has
  // none).
  function filterOptions(choices, kind) {
    const list = (Array.isArray(choices) ? choices : []).filter((c) => c && typeof c === "object");
    const present = ["video", "silent", "audio"].filter((k) => list.some((c) => ofKind(c, k)));
    const kinds = present.length > 1 ? ["all", ...present] : [];
    const k = kinds.includes(kind) ? kind : "all";
    const shown = list.filter((c) => ofKind(c, k));
    const each = (get) => [...new Set(shown.map(get).filter(Boolean))];
    const types = each(typeOf);
    const codecs = shown.every((c) => c.audio !== true) ? each(codecOf) : [];
    return { kinds, types: types.length > 1 ? types : [], codecs: codecs.length > 1 ? codecs : [] };
  }
  // The qualities a filter keeps: their places in the app's list (what a pick sends), and the
  // filter as it applies here. A part of it that none of these qualities offers (kept for the site
  // from another video) applies as "any": a filter never empties the list.
  function filterChoices(choices, filter) {
    const list = Array.isArray(choices) ? choices : [];
    const f = cleanFilter(filter);
    const kind = filterOptions(list, f.kind).kinds.includes(f.kind) ? f.kind : "all";
    const opts = filterOptions(list, kind);
    const type = opts.types.includes(f.type) ? f.type : "";
    const codec = opts.codecs.includes(f.codec) ? f.codec : "";
    const keep = [];
    list.forEach((c, i) => {
      if (!c || typeof c !== "object") return;
      if (!ofKind(c, kind)) return;
      if ((type && typeOf(c) !== type) || (codec && codecOf(c) !== codec)) return;
      keep.push(i);
    });
    return { keep, kind, type, codec, ...opts };
  }
  // ---- the button's words: end.

  // The address this page first loaded at (`download`: a page that moves in place keeps its first
  // page's og:title).
  const landedAt = location.href;
  const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;

  // ---- "Hide on this video": from here to its end mark (tools/extension/test.mjs runs it).
  // The video's address: a player reused for the next video in a feed is a new video once its
  // address changes. The element while it has none; one hidden before it had an address keeps
  // the first one it gets as the hidden video's.
  const dismissed = new WeakMap(); // element -> its address when hidden ("": none yet)
  const dismissedSrc = new Set();
  const dismiss = (v) => {
    dismissed.set(v, v.currentSrc || "");
    if (v.currentSrc) dismissedSrc.add(v.currentSrc);
  };
  const isDismissed = (v) => {
    const src = v.currentSrc || "";
    if (src && dismissedSrc.has(src)) return true;
    if (!dismissed.has(v)) return false;
    if (!src) return true;
    if (dismissed.get(v) !== "") return false;
    dismiss(v);
    return true;
  };
  // ---- "Hide on this video": end.
  // May it show here? The app's answer (Options: the button on, the site not listed), asked
  // again when older than ASK_MS, so a change in Options reaches a page already open (#532: one
  // that never reloads, as YouTube's, kept the button for good). `never`: this page's own
  // "Never on this site".
  let allowed = null;
  let askedAt = 0;
  let asking = null;
  let never = false;
  let placed = false;
  // Options → Download panels → Button size (#1278; sizeMode): Automatic, Full or Compact. It comes
  // with the app's answer, so a change in Options reaches a page already open with it.
  let size = "auto";
  let scale = 1;
  let parentFullscreen = false;
  const isSubframe = (() => {
    try {
      return typeof window !== "undefined" && Boolean(window.top) && window !== window.top;
    } catch {
      return true;
    }
  })();
  const inFullscreen = () => pageFullscreen(document, typeof window !== "undefined" ? window : null, parentFullscreen);
  // The video is in YouTube's miniplayer (miniplayerOf).
  const inMiniplayer = (v) => Boolean(v && miniplayerOf(v, upFrom));
  // A right-to-left language mirrors the button's corners as it mirrors its words: its own
  // corner is the top's end (the top left), and the others follow from there. Its own place is
  // outside the player, just above that corner, never over the picture (#2170): else just under
  // the player's bottom end (no room above: a player at the top of the window); inside the corner
  // only where neither fits or both are taken (full screen, a player filling the window, a
  // thumbnail between rows of links). See spot.
  const rtl = (ext.i18n.getMessage("@@bidi_dir") || "ltr") === "rtl";
  const HOME = { x: rtl ? 0 : 1, y: 0, out: true, side: "top" };
  const UNDER = { x: rtl ? 0 : 1, y: 1, out: true, side: "bottom" };
  const INSIDE = { x: rtl ? 0 : 1, y: 0 };
  // Hidden while the page is fullscreen, when chosen in the popup or menu (#670, #1923).
  let hideFullscreen = false;
  // Shown over YouTube's miniplayer only when chosen in the popup (#2652): off by default, it
  // covered much of an already small picture.
  let showMiniplayer = false;
  try {
    ext.storage.local.get({ hideVideoFullscreen: false, videoMiniplayer: false }).then((v) => {
      hideFullscreen = Boolean(v.hideVideoFullscreen);
      showMiniplayer = Boolean(v.videoMiniplayer);
      syncFullscreenItem();
    }).catch(() => {});
    ext.storage.onChanged.addListener((changes, area) => {
      if (area === "local" && changes.videoMiniplayer) {
        showMiniplayer = Boolean(changes.videoMiniplayer.newValue);
        // Off at once over a miniplayer showing it; on, it comes as the pointer moves over it.
        if (!showMiniplayer && video && inMiniplayer(video)) hide(true);
      }
      if (area === "local" && changes.hideVideoFullscreen) {
        hideFullscreen = Boolean(changes.hideVideoFullscreen.newValue);
        syncFullscreenItem();
        // Either way at once: a video already in full screen follows the box as it is ticked.
        if (inFullscreen() && video) {
          if (hideFullscreen) hide(true);
          else show(video);
        }
      }
      // The popup's "Reset the video button" (or another tab's move): this site's spot and filter
      // as they are kept now.
      if (area === "local" && changes.positions) {
        const kept = changes.positions.newValue && changes.positions.newValue[host];
        place = kept ? snap(kept) : HOME;
        chosen = Boolean(kept);
        auto = { v: null, at: null, t: 0 };
        pinned = null;
        if (video) position();
      }
      if (area === "local" && changes.videoFilters) {
        filter = cleanFilter(changes.videoFilters.newValue && changes.videoFilters.newValue[host]);
        if (menuOpen) fillMenu();
      }
    });
  } catch {
    // Without storage: shown, as now.
  }
  const ASK_MS = 5000;
  const answered = () => allowed !== null && Date.now() - askedAt < ASK_MS;
  let place = HOME; // where on the edge: fractions of the room (spotAt), the top's end by default
  let chosen = false; // the user put it where it is (dragged it, on this site): theirs, never moved for a page's control
  // The menu's filter on this site (#1735; cleanFilter's).
  let filter = cleanFilter(null);
  // The subtitle chosen in the menu for the current video: undefined = the app's default.
  let subKey = "";
  let subPick = undefined;
  let subPickAuto = false;
  // When the pointer was last over the video (fadeState).
  let lastOver = 0;
  let auto = { v: null, at: null, t: 0 }; // the spot found for this video, kept for a moment
  const AUTO_MS = 400;
  // Where it is on the screen, while the pointer is on it (#560): { v, left, top, w, end }.
  let pinned = null;
  let video = null; // the video it is over
  // A video gone from under its button (#503): a hover-to-play preview (YouTube's thumbnails)
  // stops as soon as the pointer leaves it for the button, since the page sees the pointer go.
  // The button stays where it was, for that video, while the pointer is on it (or its menu is
  // open), or for HOLD_MS while the pointer is still over where the video was, on its way to it;
  // a click downloads what the video was playing.
  let held = null; // { r: the video's last rectangle, at: the button's spot, d: what download sends, since }
  const HOLD_MS = 1500;
  let lastRect = null; // the video's rectangle when the button was last placed over it
  let entered = null; // what download would send, taken as the pointer reached the button: { v, d, t }
  let lastMove = 0;
  // When a key was last pressed (a key on the video's player counts as the pointer moving over
  // it, #3015).
  let lastKey = 0;
  let pointer = { x: -1, y: -1 };
  let menuOpen = false;
  let dragging = null;
  let busy = false;
  let raf = 0;
  let scan = 0;
  // Kept on screen while the keyboard is on it (not after a mouse click: that leaves focus too),
  // or for IDLE_MS after a key on the video's player (its own controls), as after the pointer's
  // move: a player keeping the keyboard's focus kept it for good (#3015: YouTube's player, given
  // that focus as F is pressed, its controls faded in full screen and the button stayed whole).
  const keyboardOn = () =>
    Boolean(shadow.activeElement && shadow.activeElement.matches(":focus-visible")) ||
    (playerFocused() && Date.now() - lastKey < IDLE_MS);
  let focusedPlayer = null;
  const playerFocused = () =>
    Boolean(video && focusedPlayer && document.activeElement === focusedPlayer &&
      focusedPlayer.contains(video) && focusedPlayer.matches(":focus-visible"));

  // ---- the button: a closed shadow tree the page's styles and scripts can't reach ----------
  const root = document.createElement("mdm-video-button");
  // Each with !important: a page's own rules can't hide or move it.
  for (const [k, v] of Object.entries({
    all: "initial", position: "fixed", "z-index": "2147483647", left: "0", top: "0", display: "none",
    contain: "layout style", opacity: "1", visibility: "visible", "pointer-events": "auto",
  })) root.style.setProperty(k, v, "important");
  const shadow = root.attachShadow({ mode: "closed" });
  // It sits on the video like the player's own controls: dark frosted glass that reads over any
  // frame (bright ones too), MDM's one blue for the action, and its own colour for each thing that
  // stops it (green done, amber the user's step, red MDM's problem, grey can't by design). Start
  // and end, never left and right: a right-to-left language mirrors it whole.
  const CSS = `
:host { all: initial; }
* { box-sizing: border-box; }
.pill, .menu, .tip, .guide {
  --go: #57cc5a; --go-hi: #47b94a; --go-ink: #08200b; --stamp: #1b7a26; --accent: #1b7a26;
  --ok: #1b7a26; --warn: #8a5300; --err: #c42b1c; --warn-dot: #F7B500;
  --bg: #fcfcfb; --bg2: #eef1f5; --bd: #c4ccd8; --tx: #111318; --tx2: #5f6676; --hov: rgba(87, 204, 90, .16);
  /* The outer edge: 3:1 or more against the light page it sits on (white 3.9, #e8e8e8 3.2). */
  --edge: #78818f;
  --sh: 0 1px 2px rgba(17, 19, 24, .18), 0 6px 14px rgba(17, 19, 24, .18);
  /* The scrollbar's thumb: --tx2 at 55 % and 85 %, worked out (Chrome 109 and 110 have no
     color-mix(); tools/extension/test.mjs checks they follow --tx2). */
  --thumb-rest: rgba(95, 102, 118, .55); --thumb-hover: rgba(95, 102, 118, .85);
  --font: "Segoe UI Variable Text", "Segoe UI", system-ui, -apple-system, Roboto, "Noto Sans", sans-serif;
}
/* A dark page (or a dark system, when the page doesn't say: wearScheme): MDM's navy board; the
   green stays. Its edge 3:1 or more against a dark page (black 5.2, #2b2b2b 3.5). */
.pill.dark, .menu.dark, .tip.dark {
  --accent: #7fe07f; --ok: #7fe07f; --warn: #ffd36b; --err: #ff99a4;
  --bg: #0c1a33; --bg2: #081226; --bd: #2a3d63; --tx: #f2f5fb; --tx2: #b7c3da; --hov: rgba(87, 204, 90, .18);
  --edge: #6b7fa8;
  --sh: 0 2px 4px rgba(0, 0, 0, .45), 0 8px 16px rgba(0, 0, 0, .45);
  --thumb-rest: rgba(183, 195, 218, .55); --thumb-hover: rgba(183, 195, 218, .85);
}
[dir="rtl"] { --font: "Segoe UI", "Segoe UI Variable Text", system-ui, -apple-system, Roboto, "Noto Sans Arabic", "Noto Sans", sans-serif; }
/* The tab: a light raised frame at the video's edge; the Download part in green, the arrow and
   the close (hide on this video) beside it, each its own square button. */
.pill {
  --s: 1;
  display: inline-flex; align-items: stretch; gap: calc(3px * var(--s)); height: calc(30px * var(--s)); padding: calc(2px * var(--s));
  background: linear-gradient(var(--bg), var(--bg2)); border: 1px solid var(--edge); border-radius: calc(5px * var(--s));
  box-shadow: var(--sh); color: var(--tx);
  font: 400 calc(12px * var(--s))/1 var(--font); white-space: nowrap;
  opacity: 0; transform: translateY(-2px);
  transition: opacity .14s ease-out, transform .14s ease-out;
  user-select: none; -webkit-user-select: none; touch-action: none;
}
.pill.shown { opacity: 1; transform: none; }
/* Faint (fadeState): still there to find, over less of the picture; whole again under the
   pointer or the keyboard at once. */
.pill.shown.faint { opacity: .3; transition-duration: .4s; }
.pill.shown.faint:hover, .pill.shown.faint:focus-within { opacity: 1; transition-duration: .1s; }
button {
  /* all: unset resets box-sizing too, past the rule above: without it a menu item's 100 % width
     plus its padding ran past the menu's edge (#81). */
  all: unset; box-sizing: border-box; display: inline-flex; align-items: center;
  color: inherit; cursor: pointer; font: inherit;
}
.go { gap: calc(6px * var(--s)); padding-inline: calc(5px * var(--s)) calc(9px * var(--s)); border-radius: calc(3px * var(--s)); }
.pill:not(.bare) .go { background: var(--go); color: var(--go-ink); box-shadow: inset 0 -1px 0 rgba(0, 0, 0, .14); }
.pill:not(.bare) .go:hover { background: var(--go-hi); }
.pill:not(.bare) .go .label { font-weight: 700; }
.more, .x { width: calc(22px * var(--s)); justify-content: center; flex: none; color: var(--tx2);
  border: 1px solid var(--bd); border-radius: calc(3px * var(--s)); background: var(--bg); }
.more:hover, .x:hover, .more[aria-expanded="true"] { background: var(--hov); color: var(--tx); }
.more svg, .x svg { width: calc(10px * var(--s)); height: calc(10px * var(--s)); }
.more[aria-expanded="true"] svg { transform: rotate(180deg); }
/* The keyboard's ring: a dark one, outside the frame. */
.pill:has(button:focus-visible) { outline: 2px solid var(--tx); outline-offset: 2px; }
button:focus-visible { outline: none; }
/* Without :has() (Firefox before 121): the ring on the Download part itself. */
@supports not selector(:has(a)) {
  .go:focus-visible { outline: 2px solid var(--tx); outline-offset: 2px; }
}
.more:focus-visible, .x:focus-visible, .act:focus-visible { box-shadow: 0 0 0 1px var(--tx) inset; }
/* Its grip (#2635): six dots at its start, on the frame, always there, and the one part that
   moves it; the logo and the words only download. Its length is its width: Firefox leaves a
   flex-basis out of the frame's own width, and the ✕ stuck out of it (#3249). */
.grip { display: grid; flex: none; width: calc(15px * var(--s)); place-content: center; grid-template-columns: repeat(2, calc(2px * var(--s)));
  gap: calc(2px * var(--s)); border-radius: calc(3px * var(--s)); cursor: grab; touch-action: none; }
.grip i { display: block; width: calc(2px * var(--s)); height: calc(2px * var(--s)); border-radius: 1px; background: currentColor; opacity: .55; }
.grip:hover, .pill.dragging .grip { background: var(--hov); }
.grip:hover i, .pill.dragging .grip i { opacity: .9; }
.icon { display: flex; align-items: center; justify-content: center; width: calc(18px * var(--s)); height: calc(18px * var(--s)); flex: none; }
.icon > * { display: none; }
.icon img { width: calc(18px * var(--s)); height: calc(18px * var(--s)); }
.icon svg { width: calc(16px * var(--s)); height: calc(16px * var(--s)); }
.pill[data-state="ready"] .icon .logo, .pill[data-state="looking"] .icon .logo,
.pill[data-state="sending"] .icon .spin, .pill[data-state="sent"] .icon .i-sent,
.pill[data-state="warn"] .icon .i-warn, .pill[data-state="err"] .icon .i-err,
.pill[data-state="off"] .icon .i-off, .pill[data-state="drm"] .icon .i-drm { display: block; }
.spin { width: calc(14px * var(--s)) !important; height: calc(14px * var(--s)) !important; border-radius: 50%; border: 2px solid rgba(8, 32, 11, .25); border-top-color: var(--go-ink);
  animation: spin .8s linear infinite; }
@keyframes spin { to { transform: rotate(360deg); } }
@keyframes shimmer { from { background-position: 100% 0; } to { background-position: -100% 0; } }
/* Its room kept from the skeleton on, as wide as the widest quality ("1080p"; "4K" sits in the
   middle of it): the quality arriving leaves the button's width, and its grip, where they were. */
.chip { font: 700 calc(10.5px * var(--s))/calc(15px * var(--s)) var(--font); color: var(--go-ink); background: rgba(255, 255, 255, .55); border-radius: 3px; padding: 0 calc(4px * var(--s));
  min-width: calc(5ch + 9px * var(--s)); text-align: center; }
.chip.skel { width: calc(5ch + 9px * var(--s)); height: calc(15px * var(--s)); padding: 0; background-size: 200% 100%;
  background-image: linear-gradient(90deg, rgba(255, 255, 255, .3), rgba(255, 255, 255, .8), rgba(255, 255, 255, .3));
  animation: shimmer 1.4s linear infinite; }
.chip:empty:not(.skel), .sub:empty, .label:empty, .acts:empty { display: none; }
.label { font-weight: 600; }
.sub { color: var(--tx2); }
/* A state says what happened in its own colour, on the frame (the green is for Download and
   arrived only). */
.pill[data-state="sent"] .label { color: var(--ok); }
.pill[data-state="warn"] .label { color: var(--warn); }
.pill[data-state="err"] .label { color: var(--err); }
.pill[data-state="off"] .label, .pill[data-state="drm"] .label { color: var(--tx2); }
.pill[data-state="sending"] .go { background: var(--go); color: var(--go-ink); }
.pill[data-state="sending"] .label { font-weight: 700; }
.acts { display: inline-flex; align-items: center; gap: 2px; padding-inline-end: calc(4px * var(--s)); }
.act { font: 600 calc(11.5px * var(--s))/1 var(--font); color: var(--accent); padding: calc(4px * var(--s)) calc(6px * var(--s)); border-radius: calc(4px * var(--s)); }
.act:hover { background: var(--hov); }
.act.fill { background: var(--go); color: var(--go-ink); }
.act.fill:hover { background: var(--go-hi); }
.pill.bare .go { cursor: default; padding-inline-end: calc(4px * var(--s)); }
.pill.bare .more { display: none; }
/* Small video, or words that wouldn't fit: the logo in green, the arrow, the close; a state keeps
   its message and its main action. */
.pill.compact .chip, .pill.compact .sub, .pill.compact .act:not(.fill) { display: none; }
.pill.compact:not(.bare) .label { display: none; }
.pill.compact:not(.bare) .go { padding-inline: calc(4px * var(--s)); }
.pill.dragging { cursor: grabbing; transition: none; transform: translateY(-1px);
  box-shadow: 0 4px 8px rgba(0, 0, 0, .25), 0 16px 32px rgba(0, 0, 0, .3); }
.pill.dragging .grip, .pill.dragging button { cursor: grabbing; }
/* The hover tip: exactly what one click gets, and how to move it. */
.tip { position: absolute; top: 36px; left: 0; max-width: 320px; width: max-content; padding: 6px 9px; border-radius: 6px;
  pointer-events: none; background: var(--bg); color: var(--tx); border: 1px solid var(--edge); box-shadow: var(--sh);
  font: 400 11.5px/1.45 var(--font); white-space: normal; display: none; }
.tip.on { display: block; }
.tip .what { display: block; font-weight: 600; }
.tip .how { display: block; color: var(--tx2); }
/* While dragging: the edge it slides along and the spots it snaps to. */
.guide { position: absolute; left: 0; top: 0; display: none; pointer-events: none; }
.guide.on { display: block; }
.line { position: absolute; }
.line.h { height: 0; border-top: 1.5px dashed rgba(255, 255, 255, .75); }
.line.v { width: 0; border-inline-start: 1.5px dashed rgba(255, 255, 255, .75); }
.snap { position: absolute; width: 10px; height: 10px; margin: -5px 0 0 -5px; border-radius: 50%;
  border: 2px solid #fff; background: var(--go); }
/* The list: paper white (MDM's navy board on a dark page), one line per quality. */
.menu {
  position: absolute; width: 318px; max-width: calc(100vw - 16px); padding: 4px; border-radius: 6px;
  background: var(--bg); color: var(--tx); border: 1px solid var(--edge); box-shadow: var(--sh);
  font: 400 12px/1.2 var(--font); display: none; white-space: nowrap;
}
.menu.open { display: block; }
.menu:focus { outline: none; }
.mh { display: flex; gap: 8px; align-items: center; padding: 6px 8px 7px; }
.mh img { width: 18px; height: 18px; flex: none; }
.mh .t { display: block; font-weight: 600; overflow: hidden; text-overflow: ellipsis; max-width: 260px; }
.mh .s { display: block; color: var(--tx2); font-size: 11px; margin-top: 2px; }
.hr { height: 1px; background: var(--bd); margin: 4px 2px; }
.cap { font: 600 10.5px/1 var(--font); color: var(--tx2); padding: 6px 8px 2px; letter-spacing: .2px; text-transform: uppercase; }
.cap[hidden] { display: none; }
.note { padding: 6px 8px; color: var(--tx2); white-space: normal; }
.note[hidden] { display: none; }
.note .why { display: block; margin-top: 3px; font-size: 11px; overflow-wrap: anywhere; }
.note.warn { color: var(--warn); }
.note a { display: inline-block; margin-top: 3px; color: var(--accent); text-decoration: underline; }
/* Its scrollbar in the menu's own ink (the browser's grey one read as a foreign part on the navy
   board): thin, no track, a muted thumb that firms up while the pointer is on the list. Chrome 109
   to 120 (the oldest this add-on takes) have no scrollbar-color: the same from its own parts. */
.rows { max-height: min(300px, 45vh); overflow: auto; overscroll-behavior: contain;
  --thumb: var(--thumb-rest); scrollbar-width: thin; scrollbar-color: var(--thumb) transparent; }
.rows:hover { --thumb: var(--thumb-hover); }
@supports not (scrollbar-color: auto) {
  .rows::-webkit-scrollbar { width: 8px; background: transparent; }
  .rows::-webkit-scrollbar-thumb { border: 2px solid transparent; border-radius: 4px; background: var(--thumb) padding-box; }
}
.menu button { position: relative; display: flex; width: 100%; height: 28px; gap: 8px; padding-inline: 8px; border-radius: 4px; cursor: default; }
.menu button:hover { background: var(--hov); }
.menu button[hidden] { display: none; }
.menu button.sel { background: var(--hov); }
.menu button.sel::before { content: ""; position: absolute; inset-inline-start: 0; top: 6px; bottom: 6px; width: 3px; border-radius: 2px; background: var(--go); }
.menu .n { width: 14px; color: var(--tx2); font-size: 11px; text-align: end; flex: none; }
.menu .q { width: 46px; font-weight: 600; flex: none; }
.menu .f { color: var(--tx2); flex: 1; overflow: hidden; text-overflow: ellipsis; }
.menu .z { color: var(--tx2); font-variant-numeric: tabular-nums; }
.menu .k { margin-inline-start: auto; padding-inline-start: 12px; color: var(--tx2); font-size: 11px; flex: none; }
.menu .k:empty { display: none; }
.menu [data-act="fullscreen"] > span:nth-child(2) { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
.menu [data-act="fullscreen"] .k { color: var(--accent); font-weight: 700; }
.menu .top .lead { color: var(--accent); font-weight: 600; }
.menu .top .f { color: var(--tx); }
.menu .best { font: 700 10px/13px var(--font); color: var(--accent); border: 1.5px solid var(--accent); border-radius: 3px; padding: 0 3px; margin-inline-start: 4px; }
.menu .mi { width: 16px; display: flex; justify-content: center; color: var(--tx2); flex: none; }
.menu .mi svg { width: 13px; height: 13px; }
.menu .top .mi { color: var(--go); }
.menu .top .mi svg { width: 14px; height: 14px; }
/* #1735: the filters, a row of chips per kind of choice (what it lists, its file type, its codec). */
.filters { display: flex; flex-direction: column; gap: 4px; padding: 2px 6px 6px; }
.filters[hidden] { display: none; }
.fg { display: flex; flex-wrap: wrap; align-items: center; gap: 4px; }
.fg .fl { font: 600 10.5px/1 var(--font); color: var(--tx2); margin-inline-end: 2px; min-width: 0; }
/* The video's subtitles: up to 32 chips; three lines at most, the rest scrolled, so the qualities keep their room. */
.fg.subs { max-height: 80px; overflow-y: auto; overscroll-behavior: contain; }
.menu .fc { width: auto; height: 22px; padding-inline: 8px; gap: 4px; border: 1px solid var(--bd); border-radius: 11px;
  font: 600 11px/1 var(--font); color: var(--tx2); background: var(--bg); cursor: pointer; }
.menu .fc:hover { background: var(--hov); color: var(--tx); }
.menu .fc[aria-checked="true"] { border-color: var(--go); background: var(--hov); color: var(--tx); }
.menu .fc:focus-visible { box-shadow: 0 0 0 1px var(--tx) inset; }
.menu .skrow { height: 24px; margin: 2px 8px; border-radius: 4px; background-size: 200% 100%;
  background-image: linear-gradient(90deg, var(--hov), rgba(127, 127, 127, .12), var(--hov));
  animation: shimmer 1.4s linear infinite; }
@media (prefers-reduced-motion: reduce) {
  .pill { transition: none; transform: none; }
  .spin, .chip.skel, .menu .skrow { animation: none; }
}
`;
  // A constructed sheet: a page whose Content-Security-Policy refuses inline styles can't strip
  // it (Firefox applies the page's policy to what a content script adds).
  try {
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(CSS);
    shadow.adoptedStyleSheets = [sheet];
  } catch {
    const style = document.createElement("style");
    style.textContent = CSS;
    shadow.appendChild(style);
  }
  // Its markup, fixed (the words go in as text): the tab, its tip, the drag's guide, its list.
  const ICON = 'fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"';
  shadow.innerHTML += `
<div class="guide"></div>
<div class="pill" part="pill" data-state="ready">
  <span class="grip" aria-hidden="true"><i></i><i></i><i></i><i></i><i></i><i></i></span>
  <button class="go" type="button">
    <span class="icon">
      <img class="logo" alt="" draggable="false">
      <span class="spin"></span>
      <svg class="i-sent" viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="8" fill="var(--ok)"/><path d="M4.6 8.2 7 10.5l4.4-4.6" stroke="#fff" stroke-width="1.7" fill="none" stroke-linecap="round" stroke-linejoin="round"/></svg>
      <svg class="i-warn" viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="8" fill="var(--warn-dot)"/><path d="M8 4.2v4.6" stroke="#1b1b1b" stroke-width="1.7" stroke-linecap="round"/><circle cx="8" cy="11.4" r="1" fill="#1b1b1b"/></svg>
      <svg class="i-err" viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="8" fill="var(--err)"/><path d="M8 4.2v4.6" stroke="#fff" stroke-width="1.7" stroke-linecap="round"/><circle cx="8" cy="11.4" r="1" fill="#fff"/></svg>
      <svg class="i-off" viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="6.4" stroke="var(--tx2)" stroke-width="1.5" fill="none"/><path d="M3.6 12.4 12.4 3.6" stroke="var(--tx2)" stroke-width="1.5"/></svg>
      <svg class="i-drm" viewBox="0 0 16 16" aria-hidden="true"><rect x="3.5" y="7" width="9" height="7" rx="1.5" fill="var(--tx2)"/><path d="M5.5 7V5.2a2.5 2.5 0 0 1 5 0V7" stroke="var(--tx2)" stroke-width="1.5" fill="none"/></svg>
    </span>
    <span class="label"></span>
    <span class="sub"></span>
    <span class="chip"></span>
  </button>
  <span class="acts"></span>
  <button class="more" type="button" aria-haspopup="menu" aria-expanded="false">
    <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M2 3.5 5 6.5 8 3.5" stroke="currentColor" stroke-width="1.4" fill="none" stroke-linecap="round"/></svg>
  </button>
  <button class="x" type="button">
    <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M2.5 2.5l5 5M7.5 2.5l-5 5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/></svg>
  </button>
</div>
<div class="tip" role="tooltip"><span class="what"></span><span class="how"></span></div>
<span class="tpl" hidden><svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2.5v8M4.8 7.4 8 10.6l3.2-3.2M3 13.5h10"/></svg></span>
<div class="menu" role="menu" tabindex="-1">
  <div class="mh"><img alt="" draggable="false"><div><span class="t"></span><span class="s"></span></div></div>
  <div class="hr"></div>
  <div class="filters" hidden></div>
  <div class="note" role="status" hidden></div>
  <div class="rows" role="group"></div>
  <div class="hr"></div>
  <button role="menuitem" data-act="window"><span class="mi"><svg viewBox="0 0 16 16" ${ICON} stroke-width="1.4"><path d="M2.5 4h11M2.5 8h11M2.5 12h7"/></svg></span><span></span></button>
  <button role="menuitem" data-act="part"><span class="mi"><svg viewBox="0 0 16 16" ${ICON} stroke-width="1.4"><path d="M3.5 2.5v11M12.5 2.5v11M3.5 8h9M6 6l-2.5 2L6 10M10 6l2.5 2L10 10"/></svg></span><span></span></button>
  <button role="menuitem" data-act="subs" hidden><span class="mi"><svg viewBox="0 0 16 16" ${ICON} stroke-width="1.4"><rect x="2" y="3.5" width="12" height="9" rx="1.5"/><path d="M4.5 8h3M9 8h2.5M4.5 10.5h7"/></svg></span><span></span></button>
  <button role="menuitem" data-act="thumb" hidden><span class="mi"><svg viewBox="0 0 16 16" ${ICON} stroke-width="1.4"><rect x="2" y="3" width="12" height="10" rx="1.5"/><circle cx="5.5" cy="6.3" r="1.1"/><path d="M2.5 11.5l3.2-2.8 2.2 1.8 2.8-3 2.8 3"/></svg></span><span></span></button>
  <div class="hr"></div>
  <button role="menuitem" data-act="home" hidden><span class="mi"><svg viewBox="0 0 16 16" ${ICON} stroke-width="1.4"><rect x="2.5" y="2.5" width="11" height="11" rx="1.5"/><path d="M9 5.5h1.5v1.5"/></svg></span><span></span></button>
  <button role="menuitem" data-act="hide"><span class="mi"><svg viewBox="0 0 16 16" ${ICON} stroke-width="1.4"><circle cx="8" cy="8" r="5.5"/><path d="M4.2 11.8l7.6-7.6"/></svg></span><span></span><span class="k">Esc</span></button>
  <button role="menuitemcheckbox" aria-checked="false" data-act="fullscreen"><span class="mi"><svg viewBox="0 0 16 16" ${ICON} stroke-width="1.4"><path d="M3 6V3h3M10 3h3v3M13 10v3h-3M6 13H3v-3"/></svg></span><span></span><span class="k"></span></button>
  <button role="menuitem" data-act="never"><span class="mi"><svg viewBox="0 0 16 16" ${ICON} stroke-width="1.4"><circle cx="8" cy="8" r="5.5"/><path d="M2.5 8h11M8 2.5c2 2 2 9 0 11M8 2.5c-2 2-2 9 0 11"/></svg></span><span></span></button>
  <button role="menuitem" data-act="settings"><span class="mi"><svg viewBox="0 0 16 16" ${ICON} stroke-width="1.4"><circle cx="8" cy="8" r="2"/><path d="M8 1.8v2M8 12.2v2M1.8 8h2M12.2 8h2M3.6 3.6l1.4 1.4M11 11l1.4 1.4M3.6 12.4 5 11M11 5l1.4-1.4"/></svg></span><span></span></button>
</div>`;
  const $ = (sel) => shadow.querySelector(sel);
  const pill = $(".pill");
  const grip = $(".grip");
  const go = $(".go");
  const label = $(".label");
  const sub = $(".sub");
  const chip = $(".chip");
  const acts = $(".acts");
  const more = $(".more");
  const closeX = $(".x");
  const tip = $(".tip");
  const guide = $(".guide");
  const menu = $(".menu");
  const note = $(".note");
  const rows = $(".rows");
  const filters = $(".filters");
  const item = (act) => menu.querySelector(`[data-act="${act}"]`);
  const dir = ext.i18n.getMessage("@@bidi_dir") || "ltr";
  for (const el of [pill, menu, tip]) el.dir = dir;
  const idleLabel = t("video_download");
  more.title = t("video_more");
  more.setAttribute("aria-label", t("video_more"));
  closeX.title = t("video_hide_here");
  closeX.setAttribute("aria-label", t("video_hide_here"));
  menu.setAttribute("aria-label", idleLabel);
  item("window").lastElementChild.textContent = t("video_all_qualities");
  item("part").lastElementChild.textContent = t("video_part");
  item("subs").lastElementChild.textContent = t("video_subs_only");
  item("thumb").lastElementChild.textContent = t("video_thumb_only");
  item("home").lastElementChild.textContent = t("video_home");
  item("hide").children[1].textContent = t("video_hide_here");
  item("fullscreen").children[1].textContent = t("popup_video_hide_fullscreen");
  function syncFullscreenItem() {
    const el = item("fullscreen");
    el.setAttribute("aria-checked", String(hideFullscreen));
    el.lastElementChild.textContent = hideFullscreen ? "✓" : "";
  }
  syncFullscreenItem();
  item("never").lastElementChild.textContent = ext.i18n.getMessage("video_never_site", [host]) || `Never on ${host}`;
  item("settings").lastElementChild.textContent = t("video_settings");
  $(".tip .how").textContent = t("video_drag_dots");

  // The look it wears (#2168, pageDark): read as it appears over a video, and again when the page
  // changes its own (a site's theme switch: its root's class, style or theme attribute) or the
  // system's does, while it's shown. Twice for a change: at once, and after a page's colour
  // transition has ended.
  const systemScheme = matchMedia("(prefers-color-scheme: dark)");
  let dark = null;
  function wearScheme(v) {
    watchScheme();
    const d = pageDark(document, v, systemScheme.matches);
    if (d === dark) return;
    dark = d;
    for (const el of [pill, menu, tip]) el.classList.toggle("dark", d);
  }
  const SCHEME_ATTRS = ["class", "style", "dark", "theme", "data-theme", "data-color-scheme", "data-color-mode", "data-bs-theme", "data-mode"];
  const schemeTimers = [];
  const rescheme = () => {
    if (schemeTimers.length) return;
    for (const ms of [120, 600]) {
      schemeTimers.push(
        setTimeout(() => {
          if (ms === 600) schemeTimers.length = 0;
          if (video && pill.classList.contains("shown")) wearScheme(video);
        }, ms),
      );
    }
  };
  const restyled = typeof MutationObserver === "function" ? new MutationObserver(rescheme) : null;
  const watched = [];
  // The page's root and body, once each, from the button's first showing on (none before).
  function watchScheme() {
    for (const el of [document.documentElement, document.body]) {
      if (!restyled || !el || watched.includes(el)) continue;
      watched.push(el);
      restyled.observe(el, { attributes: true, attributeFilter: SCHEME_ATTRS });
    }
  }
  systemScheme.addEventListener?.("change", rescheme);

  // ---- the look-ups (#703): each video's qualities, asked as its button shows ---------------
  // By what the button sends for it (its address and its own file): one look-up each, kept for
  // the page's life (the app keeps its own ten minutes, and shares one between two askings). A
  // video that plays a plain file needs none: the browser says its picture's size, and it goes
  // to MDM as a file.
  const looks = new Map();
  // Shown this long over the same video first: previews the pointer only crosses aren't looked up.
  const LOOK_DELAY_MS = 600;
  // The pointer resting this long on the button itself (#1053): the click is coming, so the
  // look-up starts now, sooner than LOOK_DELAY_MS when the pointer went straight to the button. A
  // pass over the button doesn't count.
  const REST_MS = 200;
  // A private window's video is looked up only when the user asks: the click, or the menu's arrow
  // (#1053). Neither the button showing nor the pointer resting on it sends its page to MDM.
  const PRIVATE = Boolean(ext.extension?.inIncognitoContext);
  // An answer that isn't a look-up's (no MDM, an older one, too many at once) is asked again after
  // this; meanwhile a click goes to MDM's window, as it did before.
  const LOOK_RETRY_MS = 15000;
  let lookTimer = 0;
  // A stream's manifest the page plays as its file (Safari's way, Chrome's own HLS): looked up.
  const STREAM = /\.(m3u8|mpd)(?:[?#]|$)/i;
  // A web server's programs and a page (background.js' SCRIPT_EXTENSIONS and PAGE_EXTENSIONS):
  // a file such an address sends is of another type, which only its server says (#695, #800).
  const SCRIPT_EXTENSIONS = ["php", "php3", "php4", "php5", "phtml", "asp", "aspx", "ashx", "axd", "jsp", "jspx", "do", "action", "cgi", "pl", "cfm", "py", "rb", "htm", "html", "xhtml", "shtml", "dhtml"];
  // A plain file's type as its address says it: its extension, or a script's `file=` value's
  // (stream.php?file=x.mp4: MP4); none for a script's alone (not "PHP": the file isn't one).
  function fileType(src) {
    let u;
    try {
      u = new URL(src);
    } catch {
      return "";
    }
    const ext = ((/\.([a-z0-9]{2,5})$/i.exec(u.pathname) || [])[1] || "").toLowerCase();
    if (!SCRIPT_EXTENSIONS.includes(ext) && ext) return ext;
    for (const [k, v] of u.searchParams) {
      const given = /^(file|filename)$/i.test(k) && /\.(mp4|m4v|webm|mkv|mov|avi|wmv|flv|3gp|ogv|mp3|m4a|aac|ogg|oga|opus|flac|wav|wma)$/i.exec(v.trim());
      if (given) return given[1].toLowerCase();
    }
    return "";
  }
  // The stream a page wrote into itself for its player (`html`): an .m3u8 or .mpd address, often
  // with "\/" for "/". Of several: a master list (it lists every quality), else the one of the
  // highest quality its address or its entry names ("1080p": …, {label: "1080p", file: …},
  // 1920x1080, FHD), else the first. "": none.
  function bestPageStream(html) {
    const text = String(html);
    const marks = [...text.matchAll(/https?:\\?\/\\?\/[^"'\s<>]+?\.(?:m3u8|mpd)[^"'\s<>]*/gi)];
    const found = marks.map((m, i) => {
      const end = m.index + m[0].length;
      // Its own entry: the words between it and the links beside it, not past a { or }.
      const before = text.slice(Math.max(i ? marks[i - 1].index + marks[i - 1][0].length : 0, m.index - 80), m.index);
      const after = text.slice(end, Math.min(i + 1 < marks.length ? marks[i + 1].index : text.length, end + 80));
      // "\/", "&" and "&amp;" undone in one pass: each once, never one made by another.
      const url = m[0].replace(/\\\/|\\u0026|&amp;/gi, (e) => (e === "\\/" ? "/" : "&"));
      const entry = `${before.split(/[{}]/).pop()} ${after.split(/[{}]/)[0]}`;
      return { url, height: streamHeight(url) || streamHeight(entry, true) };
    });
    const master = found.find((f) => /master/i.test(f.url) && !f.height);
    if (master) return master.url;
    return found.reduce((a, b) => (b.height > a.height ? b : a), found[0] || { url: "" }).url;
  }
  // The picture height `s` names (an address: 720p, 1280x720; an entry's words, `words`, also
  // "720": …, quality: 720, FHD). 0: none.
  function streamHeight(s, words = false) {
    const m =
      /(\d{3,4})p(?![a-z0-9])/i.exec(s) ||
      /\d{3,4}x(\d{3,4})/i.exec(s) ||
      (words && (/["'](\d{3,4})["']\s*:/.exec(s) || /(?:quality|label|height|res(?:olution)?)\W{0,3}(\d{3,4})(?!\d)/i.exec(s)));
    if (m) return Number(m[1]);
    if (!words) return 0;
    return /\b(?:4k|uhd)\b/i.test(s) ? 2160 : /\b(?:2k|qhd)\b/i.test(s) ? 1440 : /\b(?:fhd|full\s?hd)\b/i.test(s) ? 1080 : 0;
  }
  // The stream the page wrote for its video, before it plays (bestPageStream). Only on a page with
  // one video worth a button: on a feed the page's first stream may be another video's. Read only
  // as a look-up starts (startLook, pageLook), never as the button follows the pointer or the page
  // changes; kept a moment per address (reading the page is not free).
  let pageStreamAt = { t: 0, href: "", url: "" };
  function pageStream() {
    const now = Date.now();
    if (pageStreamAt.href !== location.href || now - pageStreamAt.t > 2000) {
      const one = [...videos].filter(eligible).length <= 1;
      // Where pages write it: their scripts (a player's settings) and the player's own attributes.
      // Never in the button's way: a page it can't read has none.
      const text = () => {
        try {
          return [...document.querySelectorAll("script, video, source, [data-src], [data-hls], [data-video], [data-setup], [data-config]")]
            .flatMap((e) => (e.localName === "script" ? [e.textContent] : [...(e.attributes || [])].map((a) => a.value)))
            .join("\n");
        } catch {
          return "";
        }
      };
      pageStreamAt = { t: now, href: location.href, url: one ? bestPageStream(text()) : "" };
    }
    return pageStreamAt.url;
  }
  // ---- Facebook story files ---------------------------------------------------------------
  // A Story's player often has a blob: source. Facebook supplies complete files in the
  // attachment's delivery data. Neither a DASH byte range nor the first file on the page
  // (often a preloaded story) is a substitute.
  function storyMedia(value, stream) {
    if (typeof value !== "string" || value.length > 16384) return "";
    try {
      const u = new URL(value);
      if (u.protocol !== "https:" || u.username || u.password || u.port || !/(^|\.)(?:fbcdn\.net|cdninstagram\.com)$/.test(u.hostname)) return "";
      if (!(stream ? /\.(?:mpd|m3u8)$/i : /\.mp4$/i).test(u.pathname)) return "";
      if ([...u.searchParams.keys()].some((k) => /^(?:byte(?:start|end|range)|range)$/i.test(k))) return "";
      return u.href;
    } catch {
      return "";
    }
  }

  const storyFile = (url) => storyMedia(url, false);
  const storyStream = (url) => storyMedia(url, true);

  function storyAttachment(media) {
    if (!media || (media.__typename && media.__typename !== "Video")) return null;
    const old = media.videoDeliveryLegacyFields || media;
    const delivery = media.videoDeliveryResponseFragment?.videoDeliveryResponseResult || media.videoDeliveryResponseResult || media;
    const entries = (list) => Array.isArray(list) ? list.slice(0, 16) : [];
    const progressive = entries(delivery.progressive_urls);
    const hd = (p) => typeof p?.metadata?.quality === "string" && /^hd$/i.test(p.metadata.quality);
    const src = [old.browser_native_hd_url, old.playable_url_quality_hd, old.hd_src, old.hdSrc,
      ...progressive.filter(hd).map((p) => p.progressive_url), old.browser_native_sd_url, old.playable_url, old.sd_src, old.sdSrc,
      ...progressive.map((p) => p?.progressive_url)].map(storyFile).find(Boolean);
    if (src) return { src };
    // A manifest describes both tracks. Never treat a DASH representation as the whole video.
    const stream = [old.dash_manifest_url, old.playable_url_dash, ...entries(delivery.dash_manifest_urls).map((x) => x?.manifest_url),
      ...entries(delivery.hls_playlist_urls).map((x) => x?.hls_playlist_url)].map(storyStream).find(Boolean);
    if (stream) return { stream };
    const id = media.videoID || media.videoId || media.video_id || (media.__typename === "Video" && media.id);
    if (typeof id === "string" && /^\d{6,24}$/.test(id)) return { url: "https://www.facebook.com/watch/?v=" + id };
    return null;
  }

  // The card can share a reel. Keep just its canonical address, from the closest container
  // that holds this one player. An account link, an advertisement or two reels name nothing.
  function storyReel(v) {
    const read = (node) => {
      const sure = new Map();
      for (const { u: href } of linksIn(node)) {
        // Facebook's outbound link wrapper. Read the destination without visiting the redirect.
        const wrapped = /^https:\/\/(?:l|lm|www)\.facebook\.com\/l\.php\?/.test(href.href);
        const u = wrapped ? linkTo(href.searchParams.get("u")) : href;
        if (!u || u.protocol !== "https:" || u.port || u.username || u.password) continue;
        const site = u.hostname.replace(/^(?:www|m|web)\./, "");
        const id = /^\/reels?\/([\w-]{6,32})\/?$/.exec(u.pathname)?.[1];
        if (!id) continue;
        if (site === "instagram.com" || (site === "facebook.com" && /^\d+$/.test(id))) {
          sure.set(site + id, "https://www." + site + "/reel/" + id + "/");
        }
      }
      return { sure, maybe: new Map() };
    };
    const dialog = v.closest?.('[role="dialog"]');
    const near = nearest(v, read, dialog || postAround(v, "aria-posinset"));
    if (near || !v.getBoundingClientRect) return near;
    // Facebook can mount the "View reel on Instagram" overlay separately from the player.
    // A hidden preload does not count, but a second player on screen makes it ambiguous.
    const scope = dialog || document;
    const visible = [...scope.querySelectorAll("video")].filter((p) => {
      const r = p.getBoundingClientRect();
      return r.width >= 200 && r.height >= 112 && r.right > 0 && r.bottom > 0 && r.left < innerWidth && r.top < innerHeight &&
        !p.closest('[aria-hidden="true"]') && getComputedStyle(p).visibility !== "hidden";
    });
    if (visible.length !== 1 || visible[0] !== v) return null;
    const links = [...read(scope).sure.values()];
    return links.length === 1 ? links[0] : null;
  }

  // Read JSON as data only. Walk the wrappers to find the exact card, then only its own
  // attachment, never a nested recommendation, owner or an adjacent card in the bucket.
  function storyIn(scripts, key, playerId) {
    const found = new Map();
    const records = new Map();
    // S:_ISC:<number> is a story card id. Never turn it into a watch URL.
    let number = "";
    try {
      number = /^S:_ISC:(\d+)$/.exec(atob(key))?.[1] || "";
    } catch {
      // A numeric key needs no decoding.
    }
    const matches = (x) => x === key || (number && x === number);
    let bytes = 0;
    let nodes = 0;
    for (const text of scripts) {
      if (!text) continue;
      // An incomplete scan is different from conflicting attachments. Discard partial
      // matches, but still allow a lookup on the clicked player.
      if (text.length > 12 * 1024 * 1024) return undefined;
      if (!text.includes(key) && !(number && text.includes(number)) && !/browser_native_|playable_url|progressive_urls|dash_manifest_url|hls_playlist_url/.test(text)) continue;
      if ((bytes += text.length) > 12 * 1024 * 1024) return undefined;
      const stack = [];
      try {
        stack.push(JSON.parse(text));
      } catch {
        continue;
      }
      while (stack.length) {
        const node = stack.pop();
        if (!node || typeof node !== "object") continue;
        if (++nodes > 100000) return undefined;
        if (node.__typename === "Video" && typeof node.id === "string") {
          const record = storyAttachment(node);
          if (record?.src || (record?.stream && !records.has(node.id))) records.set(node.id, record);
        }
        if ((matches(node.id) || matches(node.story_card_id) || matches(node.post_id)) && Array.isArray(node.attachments)) {
          for (const a of node.attachments) {
            const media = a?.media || a?.styles?.attachment?.media || a?.style_type_renderer?.attachment?.media;
            if (playerId && media?.id && media.id !== playerId) return null;
            const target = storyAttachment(media);
            if (target) {
              const id = media.videoID || media.videoId || media.video_id || media.id || target.src || target.stream;
              if (!found.has(id) || target.src || (target.stream && !found.get(id).src)) found.set(id, target);
            }
          }
        }
        // A separate record can supply the file by id. Never index a neighbouring card's
        // attachment as a standalone record, even if Facebook reused the video id.
        for (const child of Object.values(node)) if (child && typeof child === "object" && child !== node.attachments) stack.push(child);
      }
    }
    // undefined: no attachment here. null: conflicting matches, so don't try a different one.
    if (!found.size) {
      const record = records.get(playerId);
      return record && { ...record, id: playerId };
    }
    if (found.size !== 1) return null;
    const [id, target] = found.entries().next().value;
    const best = target.src ? target : records.get(id) || target;
    return typeof id === "string" && /^\d{6,24}$/.test(id) ? { ...best, id } : best;
  }

  async function facebookStoryTarget(v, key, check = {}) {
    const conflict = () => {
      check.conflict = true;
      return null;
    };
    if (v.mediaKeys || !key || facebookStory(location) !== key) return null;
    const playerId = facebookPlayerId(v, postAround(v, "aria-posinset"));
    const inline = storyIn((function* () {
      for (const script of document.querySelectorAll('script[type="application/json"], script[data-sjs]')) yield script.textContent;
    })(), key, playerId);
    if (inline === null) return conflict();
    if (inline?.src && playerId && inline.id === playerId) return inline;
    let player;
    if (/^blob:/.test(v.currentSrc || "")) {
      player = await send({ type: "story-player", blob: v.currentSrc });
    } else if (!v.currentSrc && v.videoHeight && Number.isFinite(v.duration) && v.duration > 0) {
      const r = v.getBoundingClientRect();
      const at = { x: r.left + r.width / 2, y: r.top + r.height / 2, height: v.videoHeight, duration: v.duration };
      player = await send({ type: "story-player", blob: "", at });
    }
    const gone = () => facebookStory(location) !== key || v.mediaKeys;
    if (gone()) return null;
    // The page's data is found by the address, which can still name an earlier story. It counts
    // only as the player's: by the player's own video id, or, when either has none, by the
    // length of its file. A page with no file has only its id.
    const ownId = playerId || player?.id || "";
    const fits = async (found) => {
      if (ownId && found.id) return found.id === ownId;
      const file = found.src || found.stream;
      if (!file || !Number.isFinite(v.duration) || v.duration <= 0) return false;
      return (await send({ type: "story-fits", url: file, duration: v.duration }))?.fits === true;
    };
    const inlineFits = Boolean(inline) && (await fits(inline));
    if (gone()) return null;
    if (inlineFits && inline.src) return inline;
    // Preserve the player's own id when the page has no card data. No nearby post links.
    const reel = !playerId && storyReel(v);
    if (reel) return { url: reel };
    const expected = playerId || inline?.id;
    if (expected && player?.id && player.id !== expected) return conflict();
    const ownFile = player?.urls?.map(storyFile).find(Boolean);
    if (ownFile) return { src: ownFile };
    const stream = (inlineFits && inline.stream) || player?.urls?.map(storyStream).find(Boolean);
    if (stream) return { stream };
    const fresh = await readStoryPage(location.pathname, key, ownId);
    if (fresh === null) return conflict();
    if (fresh && (await fits(fresh))) return fresh;
    if (ownId) return { url: "https://www.facebook.com/watch/?v=" + ownId };
    // The address names a video that can't be shown to be the player's: said, never sent.
    return inline || fresh ? conflict() : null;
  }

  async function readStoryPage(path, key, videoId) {
    // A story opened from the tray without navigating may have no data in the document.
    // On request only, read its own page using the browser's normal same-origin session.
    // No tracking parameters, redirects, executable scripts or requests to other origins.
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), 7000);
    try {
      const r = await fetch(location.origin + path, {
        mode: "same-origin", credentials: "same-origin", redirect: "error", signal: controller.signal,
      });
      if (!r.ok || !r.body) return undefined;
      const reader = r.body.pipeThrough(new TextDecoderStream()).getReader();
      let html = "";
      for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        html += value;
        if (html.length > 12 * 1024 * 1024) return undefined;
      }
      return storyIn((function* () {
        for (const m of html.matchAll(/<script\b([^>]*)>([\s\S]*?)<\/script\b[^>]*>/gi)) {
          if (/\bdata-sjs\b|\btype\s*=\s*["']application\/json["']/i.test(m[1])) yield m[2];
        }
      })(), key, videoId);
    } catch {
      return undefined;
    } finally {
      clearTimeout(timer);
      controller.abort();
    }
  }
  // ---- end of Facebook story files

  // What the button sends for a video, and its look-up's key: what it plays (its blob:) when
  // nothing names it (#1092: what the tab played for it may still be offered), else the page (the
  // stream it wrote for it, read as the look-up starts).
  const lookKey = (d) => {
    if (d.story) return `${d.url} ${d.src || d.blob} ${d.playerKey}`;
    if (d.url !== null) return `${d.url} ${d.src}`;
    return d.blob ? `played ${d.blob}` : d.page ? `page ${location.href}` : null;
  };
  // What download sends for the video now ({v, d, key}), kept a moment (the DOM walk is not free).
  let current = null;
  function describeNow(v) {
    if (!current || current.v !== v || Date.now() - current.t > 1000) {
      const d = describe(v, v.getBoundingClientRect());
      current = { v, d, key: lookKey(d), t: Date.now() };
    }
    return current;
  }
  // Whether a video is a feed's (feedVideo), kept a moment: position() asks it every frame.
  let feedSeen = { v: null, href: "", feed: false, t: 0 };
  function isFeed(v) {
    if (feedSeen.v !== v || feedSeen.href !== location.href || Date.now() - feedSeen.t > 2000) {
      feedSeen = { v, href: location.href, feed: feedVideo(v), t: Date.now() };
    }
    return feedSeen.feed;
  }
  // External <track> subtitles of a video (not sprite, thumbnail or chapter tracks).
  const SUB_NOISE_TRACK = /(?:thumb|thumbnail|sprite|storyboard|trickplay|preview|chapter)s?(?:[-_.\d]|$)/i;
  function domSubtitles(v) {
    if (!v || typeof v.querySelectorAll !== "function") return [];
    const out = [];
    const seen = new Set();
    try {
      for (const tr of v.querySelectorAll("track")) {
        const kind = String(tr.kind || tr.getAttribute?.("kind") || "").toLowerCase();
        if (kind && kind !== "subtitles" && kind !== "captions") continue;
        const raw = tr.src || tr.getAttribute?.("src") || "";
        if (!raw) continue;
        let u;
        try {
          u = new URL(raw, location.href);
        } catch {
          continue;
        }
        if (u.protocol !== "http:" && u.protocol !== "https:") continue;
        const url = u.href;
        if (seen.has(url)) continue;
        const lang = String(tr.srclang || tr.getAttribute?.("srclang") || "").trim().slice(0, 16);
        const label = String(tr.label || tr.getAttribute?.("label") || "").trim().slice(0, 60);
        if (SUB_NOISE_TRACK.test(u.pathname) || SUB_NOISE_TRACK.test(label)) continue;
        seen.add(url);
        const m = /\.(vtt|srt|ass|ssa|ttml|dfxp|webvtt)(?:[?#]|$)/i.exec(u.pathname);
        const ext = m ? (m[1].toLowerCase() === "webvtt" ? "vtt" : m[1].toLowerCase()) : "vtt";
        out.push({ url, ext, lang, label });
        if (out.length >= 32) break;
      }
    } catch {
      // Unreadable track list.
    }
    return out;
  }

  // The look-up for what the button over `c.v` sends: its plain file's own (none asked), the
  // one asked, or null.
  function lookOf(c) {
    if (!c || c.d.drm) return null;
    if (c.d.src && !STREAM.test(c.d.src)) return { file: true, height: c.v.videoHeight || 0, ext: fileType(c.d.src) };
    return (c.key && looks.get(c.key)) || null;
  }
  // A look-up worth keeping: one under way, or one that found the video (and wasn't picked from:
  // the app forgets a look-up once a quality is taken from it).
  const usable = (l) =>
    Boolean(l) && !l.picked && (l.state === "pending" || l.state === "ready" || Date.now() - l.at < LOOK_RETRY_MS);

  // Starts the look-up of what the button sends for `c` (none for a plain file, a protected video
  // or one nothing names), unless one is kept. `l.done` resolves once it ended. `byUser`: the user's
  // click or menu, for which one the app was too busy for before the click (other videos' early
  // look-ups running, #1053) is asked again rather than kept.
  function startLook(c, byUser = false) {
    if (!c || !c.key || c.d.drm || (c.d.src && !STREAM.test(c.d.src))) return null;
    // Opening a story from the tray can require a same-origin page request. Never on hover.
    if (c.d.story && !byUser) return null;
    const kept = looks.get(c.key);
    // A hover finishing after a pick must leave the handoff alone; a new click may refresh it.
    if (kept?.picked && !byUser) return kept;
    if (c.d.story && kept && (kept.state === "no-story" || Date.now() - kept.at > 60000)) looks.delete(c.key);
    else if (usable(kept) && !(byUser && kept.state === "busy")) return kept;
    // Nothing names it and it plays nothing yet: the stream its page wrote for it; none, nothing
    // to look up.
    const page = c.d.url === null && !c.d.blob && c.d.page ? pageStream() : "";
    if (c.d.url === null && !c.d.blob && !page) return null;
    const og = location.href === landedAt ? document.querySelector('meta[property="og:title"]')?.content : "";
    const domSubs = domSubtitles(c.v);
    const asked = {
      src: c.d.src || page,
      title: (og || document.title || "").trim(),
      url: c.d.url,
      at: c.d.at,
      ...(c.d.embed ? { embed: true } : {}),
      ...(domSubs.length ? { subs: domSubs } : {}),
    };
    const l = { state: "pending", at: Date.now(), href: location.href, asked };
    looks.set(c.key, l);
    const alive = () => looks.get(c.key) === l && location.href === l.href && (!c.d.story ||
      (c.v.isConnected && !c.v.mediaKeys && storyPlayerKey(c.v) === c.d.playerKey && (!c.d.blob || c.v.currentSrc === c.d.blob)));
    // A look-up (`more`: #1092's stream the tab played, in place of the page's) followed until
    // `end`: the background's first answer and the state it came to.
    const lookUp = async (more, end) => {
      const r = await within(send({ type: "video-lookup", ...asked, ...more }), Math.max(1, Math.min(LOOKUP_MS, end - Date.now())));
      let s = replyState(r) || { state: "gone" };
      if (s.state === "pending") {
        s =
          (await followLookup(s, {
            ask: (token, ms) => within(send({ type: "video-poll", token }), ms),
            alive,
            sleep: (ms) => new Promise((wake) => setTimeout(wake, ms)),
            now: Date.now,
            end,
          })) || { state: "gone" };
      }
      return { r, s };
    };
    const finish = (s) => {
      Object.assign(l, s, { at: Date.now() });
      if (alive() && current && current.key === c.key) {
        render();
        if (menuOpen) fillMenu();
      }
      return l;
    };
    l.done = (async () => {
      if (c.d.story) {
        // Facebook can advance the player while the address still names an old story.
        // First identify the media the tab actually played. No story page request or
        // post lookup is necessary when the MP4 header uniquely matches the player.
        const loaded = await playedLook(c.v, lookUp, alive, true);
        if (!alive()) return finish({ state: "no-story" });
        if (loaded?.file || loaded?.storyStream) return finish(loaded);
        if (loaded?.state === "several") return finish({ state: "no-story", conflict: true });
        const check = {};
        // The video of the picture track this player loaded: tied to the player, not to the
        // address bar, which can still name an earlier story.
        const target = loaded?.storyVideo ? { url: "https://www.facebook.com/watch/?v=" + loaded.storyVideo }
          : await facebookStoryTarget(c.v, c.d.story, check);
        if (check.conflict) return finish({ state: "no-story", conflict: true });
        if (!alive()) return finish({ state: "no-story" });
        if (target?.src) return finish({ state: "ready", file: true, played: target.src, ext: "mp4" });
        if (!target?.url && !target?.stream) return finish({ state: "no-story" });
        if (target.stream) {
          l.storyStream = asked.src = target.stream;
        } else {
          // A video id without a progressive file goes through the normal watch-page lookup.
          l.storyUrl = asked.url = target.url;
          if (target.url.startsWith("https://www.instagram.com/reel/")) asked.storyReel = true;
        }
      }
      // #2324: a page's own sound player playing a blob: (a sound its page fetched, or streams):
      // what the tab loaded for it first, then the page. Such a page is rarely one yt-dlp reads
      // (a site's own player, often behind a sign-in), and this asks the app nothing: an MDM
      // that can't look up opened its window with the page, which found no sound in it.
      const sound = c.d.blob && soundIn(c.v) ? await playedLook(c.v, lookUp, alive) : null;
      if (sound && sound.show) l.show = sound.show;
      const { r, s: found } = sound ? { r: null, s: sound } : await lookUp({}, l.at + LOOKUP_MS);
      if (r && r.show) l.show = String(r.show);
      if (r && r.post && !c.d.story) l.post = String(r.post);
      let s = found;
      // #1092: the page found nothing (a feed, a post yt-dlp can't read, a site it doesn't
      // know): what the tab played for this video, when something fits it.
      // Not for an embedded YouTube player (#1965): what its page played is the page's own.
      if (!sound && !c.d.embed && !c.d.story && playedWanted(s) && alive()) {
        // Nothing played yet: the stream its page wrote for it, within the same minute (the
        // look-up ends then, whatever it found).
        const p =
          (await playedLook(c.v, lookUp, alive)) ||
          (!page && c.d.page && alive() ? await pageLook(lookUp, l.at + LOOKUP_MS) : null);
        if (p) {
          if (p.show) l.show = p.show;
          // The page's look-up's words go with it.
          s = { reason: undefined, message: undefined, notice: undefined, ...p };
        }
      }
      return finish(s);
    })();
    render();
    return l;
  }

  // What a player is, for the background's choice of what the tab played for it (#1092): its
  // length (live or not), its picture's height, a sound player or not, when it began to load
  // what it plays, when the next player of the page began to (a feed's next video), and whether
  // it is the page's only one playing something. A page's own sound player: its <audio>'s.
  function playedFacts(p) {
    const v = mediaOf(p);
    const others = [...videos, ...audios].filter((o) => o !== v && (o.currentSrc || o.src));
    const at = began.get(v) || 0;
    const next = at ? others.map((o) => began.get(o) || 0).filter((x) => x > at) : [];
    const d = v.duration;
    return {
      duration: Number.isFinite(d) && d > 0 ? d : 0,
      live: d === Infinity,
      height: v.videoHeight || 0,
      audio: v.localName === "audio",
      began: at,
      nextBegan: next.length ? Math.min(...next) : 0,
      alone: !others.length,
    };
  }

  // What the tab played for `v`, asked when its page's look-up found nothing (#1092), as a
  // look-up's state: a file, offered as one (`file`, its address in `src`); a stream, looked up in
  // its turn (its qualities); "several" when more than one fits and none is clearly this one (said,
  // never guessed). `played`: what it is, for the window too. Null: nothing fits. `lookUp`:
  // startLook's.
  async function playedLook(v, lookUp, alive, story = false) {
    const r = await within(send({ type: "video-played", ...playedFacts(v), ...(story ? { story: true } : {}) }), LOOKUP_MS);
    if (r && Number(r.several) > 0) return { state: "several" };
    if (story && r && typeof r.storyVideo === "string" && /^\d{6,24}$/.test(r.storyVideo)) return { storyVideo: r.storyVideo };
    const p = r && r.played;
    if (!p || typeof p.url !== "string" || !/^https?:/i.test(p.url) || !alive()) return null;
    if (story && !(p.stream ? storyStream(p.url) : storyFile(p.url))) return null;
    if (!p.stream) {
      return {
        state: "ready",
        file: true,
        src: p.url,
        played: p.url,
        ext: String(p.ext || "").slice(0, 8),
        height: Number(p.height) || v.videoHeight || 0,
        size: Number(p.size) || 0,
      };
    }
    const { r: again, s } = await lookUp({ played: p.url, ...(story ? { src: p.url } : {}) }, Date.now() + LOOKUP_MS);
    if (story) return { ...s, storyStream: p.url };
    return { ...s, played: p.url, ...(again && again.show ? { show: String(again.show) } : {}) };
  }

  // The stream its page wrote for a video (`pageStream`), looked up as its `src` until `end`: its
  // qualities. Null unless that found some.
  async function pageLook(lookUp, end) {
    const url = pageStream();
    if (!url || Date.now() >= end) return null;
    const { r, s } = await lookUp({ src: url }, end);
    return s && s.state === "ready" ? { ...s, ...(r && r.show ? { show: String(r.show) } : {}) } : null;
  }

  // The look-up starts once the button stayed a moment over the same video.
  // (Asked again for the same video, as each move of the pointer does, the wait goes on.)
  let lookingFor = null;
  function scheduleLook(v) {
    if (lookingFor === v) return;
    clearTimeout(lookTimer);
    lookingFor = v;
    lookTimer = setTimeout(() => {
      lookingFor = null;
      if (video === v && v.isConnected && pill.classList.contains("shown")) startLook(describeNow(v));
      // Its skeleton goes when there was nothing to look up after all.
      if (video === v) render();
    }, LOOK_DELAY_MS);
  }

  // A wait that calls `go(v)` once the pointer rested `ms` on the button over video `v`: `rest(v)`
  // starts it (for the same video again, the wait goes on rather than starting over), `leave()`
  // drops it (the pointer only passed over the button). `set` and `clear`: the page's timers.
  function restWait(ms, go, set, clear) {
    let timer = 0;
    let on = null;
    return {
      rest(v) {
        if (on === v) return;
        clear(timer);
        on = v;
        timer = set(() => {
          on = null;
          go(v);
        }, ms);
      },
      leave() {
        clear(timer);
        on = null;
      },
    };
  }
  // Rested on the button, still over the same video: its look-up (startLook keeps one per video,
  // so the click, the menu and a second rest share it).
  const resting = restWait(
    REST_MS,
    (v) => {
      if (!PRIVATE && video === v && v.isConnected && root.matches(":hover")) startLook(describeNow(v));
    },
    (f, ms) => setTimeout(f, ms),
    (id) => clearTimeout(id),
  );

  // ---- what it shows ------------------------------------------------------------------------
  // `status`: what happened after a click (sending, sent, the user's step, MDM's problem, off),
  // shown instead of the quality until it ends: {state, text, sub, acts: [[name, words]], …}.
  let status = null;
  let statusTimer = 0;
  let fullWidth = 0; // its width with its words (compact or not is decided from it)
  function setStatus(s, ms) {
    status = s;
    clearTimeout(statusTimer);
    if (ms) statusTimer = setTimeout(endStatus, ms);
    render();
    lastMove = Date.now();
  }
  // A status ends after its time, but not while the pointer or the keyboard is on it.
  function endStatus(now) {
    if (!now && status && (root.matches(":hover") || keyboardOn())) {
      statusTimer = setTimeout(endStatus, 1000);
      return;
    }
    clearTimeout(statusTimer);
    status = null;
    render();
  }

  function measureFullWidth() {
    const was = pill.classList.contains("compact");
    pill.classList.remove("compact");
    fullWidth = pill.offsetWidth;
    if (was) pill.classList.add("compact");
  }

  function render() {
    const c = video ? describeNow(video) : null;
    const look = lookOf(c);
    const state = status ? status.state : c && c.d.drm ? "drm" : look && look.state === "pending" ? "looking" : "ready";
    pill.dataset.state = state;
    let text = idleLabel;
    let small = "";
    let buttons = [];
    if (state === "drm") {
      text = t("video_drm");
      small = `· ${t("video_cant_save")}`;
    } else if (status) {
      text = status.text;
      small = status.sub ? `· ${status.sub}` : "";
      buttons = status.acts || [];
    }
    label.textContent = text;
    sub.textContent = small;
    // Its skeleton from the moment its look-up is set to start (LOOK_DELAY_MS on): the button
    // has its width as it appears, rather than growing under a pointer on its way to the grip.
    const quality = state === "ready" || state === "looking"
      ? chipFor(look, t) || (!look && video && lookingFor === video ? { skeleton: true } : null)
      : null;
    chip.className = `chip${quality && quality.skeleton ? " skel" : ""}${quality && quality.hd ? " hd" : ""}`;
    chip.textContent = quality && quality.text ? quality.text : "";
    acts.replaceChildren(
      ...buttons.map(([name, words]) => {
        const b = document.createElement("button");
        b.type = "button";
        // The one way on that matters most is green ("Retry", "Open post").
        b.className = name === "retry" || name === "post" ? "act fill" : "act";
        b.dataset.act = name;
        b.textContent = words;
        return b;
      }),
    );
    const bare = state !== "ready" && state !== "looking";
    pill.classList.toggle("bare", bare);
    pill.classList.toggle("acting", buttons.length > 0);
    if (bare && menuOpen) closeMenu();
    go.setAttribute("aria-label", [text, small.replace(/^· /, ""), quality && quality.text].filter(Boolean).join(", "));
    $(".tip .what").textContent = bare ? [text, small].filter(Boolean).join(" ") : tipFor(look, t, lang);
    // Its width with its words: compact or not follows from it and the video's.
    measureFullWidth();
    if (video) position();
  }

  // ---- which video ----------------------------------------------------------------------------
  const videos = document.getElementsByTagName("video");
  const audios = document.getElementsByTagName("audio");

  // When each player began to load what it plays (#1092): a feed's player loads the next video
  // while this one plays, and what came in between is this one's (playedFacts). Unknown (0) for
  // one that began before this script ran.
  const began = new WeakMap();
  const onLoadStart = (e) => {
    if (e.target instanceof HTMLMediaElement) began.set(e.target, Date.now());
  };

  // An element's shadow root, closed ones too: a player built as a web component may close its
  // own (the page's scripts can't reach its <video>; the extension can: Chromium's
  // dom.openOrClosedShadowRoot, Firefox's openOrClosedShadowRoot for content scripts).
  const shadowOf = (n) => {
    try {
      if (ext.dom && typeof ext.dom.openOrClosedShadowRoot === "function") return ext.dom.openOrClosedShadowRoot(n) || null;
      return n.openOrClosedShadowRoot || null;
    } catch {
      return null;
    }
  };

  // Videos inside shadow roots (players built as web components), looked for again every few
  // seconds at most.
  let shadowed = [];
  let shadowedAt = 0;
  function shadowVideos() {
    if (Date.now() - shadowedAt < 3000) return shadowed;
    shadowedAt = Date.now();
    const found = [];
    const walk = (root, depth) => {
      if (depth > 4) return;
      const w = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT);
      for (let n = w.nextNode(), seen = 0; n && seen < 20000; n = w.nextNode(), seen++) {
        // A closed one asked of custom elements only (a name with a dash), the players built
        // that way: asking every element of a big page every few seconds would cost too much.
        const sr = n.shadowRoot || (n.localName.includes("-") ? shadowOf(n) : null);
        if (sr) {
          found.push(...sr.querySelectorAll("video"));
          walk(sr, depth + 1);
        }
      }
    };
    walk(document.documentElement, 0);
    shadowed = found;
    return found;
  }

  // ---- ads: from here to its end mark, run as is by tools/extension/test.mjs. A pre-roll ad's
  // player (Google's IMA ads, the ad servers' own files, an ad frame): not the video the page is
  // about. Its button handed MDM the ad (a news site's video, while its ad played); the page's own
  // video, under the ad or once it ended, gets the button instead. `page`: this frame's address.
  const AD_HOSTS = /(^|\.)(?:2mdn\.net|doubleclick\.net|googlesyndication\.com|imasdk\.googleapis\.com)$/i;
  function adVideo(v, page) {
    try {
      if (AD_HOSTS.test(new URL(page).hostname)) return true;
      const src = String((v && (v.currentSrc || v.getAttribute?.("src"))) || "");
      if (!/^https?:/i.test(src)) return false;
      const u = new URL(src, page);
      // Google's ads play from its redirector's /videoplayback (YouTube's own videos don't).
      return AD_HOSTS.test(u.hostname) || (u.hostname === "redirector.gvt1.com" && u.pathname.startsWith("/videoplayback"));
    } catch {
      return false;
    }
  }
  // ---- ads: end.

  // ---- painted: from here to its end mark, run as is by tools/extension/test.mjs. A player
  // that paints its video's picture on a canvas of its own over the <video>, kept transparent:
  // TikTok's in Chromium (its frames drawn, sharpened, on a canvas beside the video, the video at
  // opacity 0) showed no button over a video that plays. A transparent video counts as shown when a
  // visible canvas in its own player covers the same box. `r`: the video's rectangle.
  function paintedOver(v, r) {
    const near = (a, b) => Math.abs(a - b) <= 4;
    try {
      const box = v.parentElement;
      for (const c of box ? box.querySelectorAll("canvas") : []) {
        const q = c.getBoundingClientRect();
        if (!near(q.left, r.left) || !near(q.top, r.top) || !near(q.width, r.width) || !near(q.height, r.height)) continue;
        const s = getComputedStyle(c);
        if (s.visibility !== "hidden" && s.display !== "none" && Number(s.opacity) > 0.05) return true;
      }
    } catch {
      // Nothing painted over it.
    }
    return false;
  }
  // ---- painted: end.

  // ---- scheme: from here
  // #2168: the button and its list wear the page's own look, dark or light, not only the system's
  // (a dark site on a light system showed a white button, and the other way round). First what
  // the page declares: `color-scheme` on its root naming one of them, or its color-scheme meta
  // doing so; else the colour behind the video, the first opaque background from its player out
  // to the page; else the system's setting, as before. Read as the button appears and when the
  // page changes its look (wearScheme), never per frame.
  // A computed colour's relative luminance (WCAG) and its alpha; null for one it can't read.
  function colorOf(text) {
    const s = String(text || "").trim().toLowerCase();
    const m = /^([a-z-]+)\((.*)\)$/.exec(s);
    if (!m) return null;
    const p = m[2].split(/[\s,/]+/).filter(Boolean);
    const num = (x, scale) => (x.endsWith("%") ? parseFloat(x) / 100 : parseFloat(x) / scale);
    const a = p.length > (m[1] === "color" ? 4 : 3) ? num(p[p.length - 1], 1) : 1;
    const lin = (c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
    let y = NaN;
    if (m[1] === "rgb" || m[1] === "rgba") {
      const [r, g, b] = p.slice(0, 3).map((x) => num(x, 255));
      y = 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
    } else if (m[1] === "color" && (p[0] === "srgb" || p[0] === "display-p3")) {
      const [r, g, b] = p.slice(1, 4).map((x) => num(x, 1));
      y = 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
    } else if (m[1] === "oklch" || m[1] === "oklab") {
      y = num(p[0], 1) ** 3; // OKLab's lightness is the cube root of luminance
    } else if (m[1] === "lab" || m[1] === "lch") {
      const l = num(p[0], 1) * (p[0].endsWith("%") ? 100 : 1);
      y = l > 8 ? ((l + 16) / 116) ** 3 : l / 903.3;
    }
    return Number.isFinite(y) && Number.isFinite(a) ? { y: Math.min(1, Math.max(0, y)), a } : null;
  }
  // "dark" or "light" alone (color-scheme: dark, only dark): true or false; null for both,
  // neither or "normal".
  function oneScheme(text) {
    const s = String(text || "").toLowerCase();
    const light = /(^|\s)light(\s|$)/.test(s);
    const dark = /(^|\s)dark(\s|$)/.test(s);
    return light === dark ? null : dark;
  }
  function declaredDark(doc) {
    for (const el of [doc.documentElement, doc.body]) {
      const d = el ? oneScheme(getComputedStyle(el).colorScheme) : null;
      if (d !== null) return d;
    }
    const meta = doc.querySelector?.('meta[name="color-scheme"]');
    return meta ? oneScheme(meta.getAttribute("content")) : null;
  }
  // The page behind the video: past the player's own box (as big as the video or within a few
  // pixels of it: its black is the picture's frame, not the page), the first opaque background
  // out to the page's root. None (a page drawn by an image or a gradient): light words on it say
  // it's dark; anything else isn't known.
  function backdropDark(doc, v) {
    const r = v.getBoundingClientRect();
    const page = [doc.documentElement, doc.body];
    const up = (el) => el.parentElement || el.getRootNode?.()?.host || null;
    let ink = null;
    for (let el = up(v); el; el = up(el)) {
      if (!page.includes(el)) {
        const q = el.getBoundingClientRect();
        if (q.width <= r.width + 24 && q.height <= r.height + 24) continue;
      }
      const s = getComputedStyle(el);
      const c = colorOf(s.backgroundColor);
      if (c && c.a >= 0.9) return c.y < 0.4;
      if (!ink) ink = colorOf(s.color);
    }
    return ink && ink.a >= 0.9 && ink.y > 0.6 ? true : null;
  }
  // True: dark. `systemDark`: the system's setting, for a page that says nothing.
  function pageDark(doc, v, systemDark) {
    try {
      const declared = declaredDark(doc);
      if (declared !== null) return declared;
      const behind = v && typeof v.getBoundingClientRect === "function" ? backdropDark(doc, v) : null;
      if (behind !== null) return behind;
    } catch {
      // A page that can't be read: the system's.
    }
    return Boolean(systemDark);
  }
  // ---- scheme: end.

  // ---- a page's own sound player: from here to its end mark, run as is by
  // tools/extension/test.mjs. A sound its page plays with a player the page draws itself: the
  // page keeps the <audio> out of sight (display: none, no size) and plays it from its own
  // waveform and buttons, as Freesound's players do (#2324), so none of them had a button. The
  // box around that <audio> the size of a sound player takes the button for it: the nearest box
  // at most SOUND_UP levels up, holding no other player, no taller than a player (MAX_SOUND_H).
  // Only an <audio> with something to play that is a player's (its controls on, under the page's
  // own, or it played): a file of its own (http or https: sent as that file), or a blob: (a
  // stream the page feeds it, or a file the page fetched itself and plays from memory, as a
  // site's player behind a sign-in may: looked up as a video's blob: is, then what the tab loaded
  // for it, #1092). An <audio> shown with its controls has a button of its own; a page's hidden
  // sounds in another kind of box (a column, a header, the page) get none.
  const SOUND_UP = 4;
  const MAX_SOUND_H = 480;
  function soundBox(a) {
    if (!a || !a.isConnected || !/^(?:https?|blob):/i.test(a.currentSrc || "")) return null;
    if (!a.controls && a.paused && !(a.played && a.played.length)) return null;
    const own = a.getBoundingClientRect();
    if (own.width >= MIN_W && own.height >= MIN_AUDIO_H) return null;
    for (let n = a.parentElement, i = 0; n && i < SOUND_UP; n = n.parentElement, i += 1) {
      if (n === document.body || n === document.documentElement) return null;
      const r = n.getBoundingClientRect();
      if (r.width < MIN_W || r.height < MIN_AUDIO_H) continue;
      return r.height <= MAX_SOUND_H && n.querySelectorAll("audio, video").length === 1 ? n : null;
    }
    return null;
  }
  // ---- a page's own sound player: end.

  // The page's own sound players (soundBox) now, each kept with its <audio> (soundOf).
  const soundOf = new WeakMap();
  function soundPlayers() {
    const found = [];
    for (const a of [...audios].slice(0, 200)) {
      const box = soundBox(a);
      if (!box) continue;
      soundOf.set(box, a);
      found.push(box);
    }
    return found;
  }
  // The <audio> the page's own player `v` plays, while it is still that player's; else null.
  function soundIn(v) {
    const a = soundOf.get(v);
    return a && soundBox(a) === v ? a : null;
  }
  // What plays for the button's `v`: a page's own sound player's <audio>, else `v` itself.
  const mediaOf = (v) => (v && soundIn(v)) || v;

  function eligible(v) {
    if (!v.isConnected || isDismissed(v)) return false;
    const sound = soundIn(v);
    if (adVideo(sound || v, location.href)) return false;
    const r = v.getBoundingClientRect();
    const audio = Boolean(sound) || v instanceof HTMLAudioElement;
    if (audio ? !(sound || v.controls) || r.width < MIN_W || r.height < MIN_AUDIO_H : r.width < MIN_W || r.height < MIN_H) {
      return false;
    }
    // A short muted loop without controls, that its site doesn't name (decorative).
    if (decorative(v)) return false;
    const s = getComputedStyle(v);
    return s.visibility !== "hidden" && s.display !== "none" && (Number(s.opacity) > 0.05 || paintedOver(v, r));
  }

  function siteVideos() {
    if (typeof location !== "undefined" && /(^|\.)(?:drive|docs)\.google\.com$/.test(location.hostname)) {
      return (
        document.querySelectorAll?.(
          "iframe.drive-viewer-video-iframe, iframe.drive-viewer-iframe, iframe.h3t5Od, iframe[src*='/viewer/main'], iframe[src*='youtube.googleapis.com'], iframe[src*='driveid='], iframe[src*='docid=']",
        ) || []
      );
    }
    // A YouTube player embedded in another site, before it plays: its <video> waits out of sight
    // (above the player) while the player shows the video's picture, so nothing was under the
    // pointer. The player itself takes the button then; its page (…/embed/<id>) names the video.
    if (
      typeof location !== "undefined" &&
      /^(?:www\.)?youtube(?:-nocookie)?\.com$/.test(location.hostname) &&
      location.pathname.startsWith("/embed/")
    ) {
      const player = document.querySelector?.("#movie_player");
      const v = player && player.querySelector("video");
      const p = player && player.getBoundingClientRect();
      const r = v && v.getBoundingClientRect();
      const apart = !r || r.bottom <= p.top || r.top >= p.bottom || r.right <= p.left || r.left >= p.right;
      if (player && apart) return [player];
      return [];
    }
    // A YouTube player embedded in this page (#1965, embeddedYouTube): taken only where the page
    // covers it (videoAt).
    const frames = document.querySelectorAll?.("iframe[src*='youtube.com/embed/'], iframe[src*='youtube-nocookie.com/embed/']") || [];
    return [...frames].filter((f) => embeddedYouTube(f));
  }

  // The topmost eligible video under (x, y): players lay their controls over the video, so the
  // video itself rarely gets the pointer's events.
  function videoAt(x, y) {
    let best = null;
    for (const v of [...videos, ...audios, ...shadowVideos(), ...siteVideos(), ...soundPlayers()]) {
      const r = v.getBoundingClientRect();
      if (x < r.left || x > r.right || y < r.top || y > r.bottom || !eligible(v)) continue;
      // An embedded YouTube player the pointer reaches is its frame's own copy's to show (#1965):
      // two buttons otherwise, as the pointer enters it.
      if (v.localName === "iframe" && embeddedYouTube(v) && document.elementFromPoint(x, y) === v) continue;
      if (!best || r.width * r.height < best.r.width * best.r.height) best = { v, r };
    }
    return best && best.v;
  }

  // ---- placing it -------------------------------------------------------------------------
  // `place` is where it sits in the room the video leaves around it: x and y from 0 to 1, one of
  // them 0 or 1 (on an edge).
  function rects() {
    const r = held ? held.r : (lastRect = video.getBoundingClientRect());
    const w = pill.offsetWidth || 150;
    const h = pill.offsetHeight || 30;
    return { r, w, h, roomX: Math.max(0, r.width - w - 2 * INSET), roomY: Math.max(0, r.height - h - 2 * INSET) };
  }

  // The points of a spot (a viewport rectangle, the button's size) where the page is asked what
  // lies under it: across the whole of it, `step` apart at most, on three lines (its top, its
  // middle and its bottom, `inset` inside its edges). Its middle and four corners alone missed a
  // control under one end of it (#1582: Bilibili's feedback button at the player's top right,
  // under the button's end and between its corners), so the button covered it there.
  function probes(b, step = 12, inset = 3) {
    const ix = Math.min(inset, Math.max(0, b.right - b.left) / 2);
    const iy = Math.min(inset, Math.max(0, b.bottom - b.top) / 2);
    const w = Math.max(0, b.right - b.left - 2 * ix);
    const h = Math.max(0, b.bottom - b.top - 2 * iy);
    const across = Math.max(2, Math.min(32, Math.ceil(w / step)) + 1);
    const xs = Array.from({ length: across }, (_, i) => b.left + ix + (w * i) / (across - 1));
    const ys = [b.top + iy, b.top + iy + h / 2, b.bottom - iy];
    return ys.flatMap((y) => xs.map((x) => [x, y]));
  }

  // Is a control of the page under this spot (a viewport rectangle)? What counts is something
  // on top of the video that the user clicks and that is much smaller than the video: a button,
  // a small link, a watch-later or menu button on a preview (#421); a link or layer over the
  // whole video isn't one. On the video itself, and below it, is nothing to cover.
  function onControl(b, video, videoRect) {
    const area = (x) => Math.max(0, x.width) * Math.max(0, x.height);
    const small = (el) => area(el.getBoundingClientRect()) < area(videoRect) / 5;
    // Each element judged once, however many of the points it lies under.
    const judged = new Set();
    for (const [x, y] of probes(b)) {
      for (const el of document.elementsFromPoint(x, y)) {
        if (el === root) continue;
        if (el === video || el.contains(video)) break;
        if (judged.has(el)) continue;
        judged.add(el);
        const control = el.closest("button, [role=button], a[href], input, select, [onclick]");
        if (control && !control.contains(video) && small(control)) return true;
        if (small(el) && getComputedStyle(el).cursor === "pointer") return true;
      }
    }
    return false;
  }

  // Outside the player, another video under this spot (the next post's, in a feed), or a bar the
  // page keeps in place over its content (a site's header, fixed or sticky): the button would
  // cover that picture, or sit on the page's own bar. `b`: a viewport rectangle.
  function takenOutside(b) {
    // By their boxes first: a page's player can keep its video where the page's own look-up of
    // what is at a point doesn't see it (in a shadow root, under a layer that takes no pointer).
    // Nor right next to another one (within NEAR_PX): between two posts' videos it would read as
    // the next one's button.
    const NEAR_PX = 12;
    for (const v of [...videos, ...shadowVideos(), ...siteVideos(), ...soundPlayers()]) {
      if (v === video) continue;
      const q = v.getBoundingClientRect();
      if (q.width > 0 && q.height > 0 && b.left - NEAR_PX < q.right && q.left < b.right + NEAR_PX && b.top - NEAR_PX < q.bottom && q.top < b.bottom + NEAR_PX) return true;
    }
    const judged = new Set();
    for (const [x, y] of probes(b, 24)) {
      for (const el of document.elementsFromPoint(x, y)) {
        if (el === root) continue;
        if (el === video || el.contains(video)) break;
        if (el.localName === "video") return true;
        for (let e = el; e && !e.contains(video) && !judged.has(e); e = e.parentElement) {
          judged.add(e);
          const p = getComputedStyle(e).position;
          if (p === "fixed" || p === "sticky") return true;
        }
      }
    }
    return false;
  }

  // Where it goes now: the place the user gave it, else its own place outside the player (HOME,
  // above the top's end; UNDER, below the bottom's end), else inside, the default corner or the
  // next corner free of the page's own controls (a thumbnail's watch-later button at the top
  // right, #421). A spot outside counts where it fits in the window (spotAt) and covers none of
  // the page's controls, another video nor its header bar. Over the same video it only ever goes
  // on to the next spot, never back to one it left: a hover-to-play preview (YouTube's thumbnails, #560) shows
  // its sound and captions buttons while the pointer is over the video and hides them as the
  // pointer reaches the button, so going back when they hide, then away again when they show,
  // kept the button jumping from under the pointer. Mirrored for right to left.
  const CORNERS = rtl ? [{ x: 1, y: 0 }, { x: 1, y: 1 }, { x: 0, y: 1 }] : [{ x: 0, y: 0 }, { x: 0, y: 1 }, { x: 1, y: 1 }];
  const ORDER = [HOME, UNDER, INSIDE, ...CORNERS];
  function spot(r, w, h) {
    if (chosen) return place;
    // Still while its menu is open: the player's own controls come and go as the pointer moves
    // over the video, and the menu's rows would move away from under it.
    if (menuOpen && auto.v === video && auto.at) return auto.at;
    const now = Date.now();
    const same = auto.v === video;
    if (same && now - auto.t < AUTO_MS) return auto.at;
    const from = same ? Math.max(0, ORDER.indexOf(auto.at)) : 0;
    let at = same ? auto.at : INSIDE;
    for (const c of ORDER.slice(from)) {
      const p = spotAt(r, w, h, c, INSET, GAP, view());
      if (c.out && !p.out) continue;
      const b = { left: p.left, top: p.top, right: p.left + w, bottom: p.top + h };
      if (onControl(b, video, r) || (c.out && takenOutside(b))) continue;
      at = c;
      break;
    }
    auto = { v: video, at, t: now };
    return at;
  }

  // The window's size: where a spot outside the player must fit.
  const view = () => ({ width: innerWidth, height: innerHeight });

  function position() {
    if (!video) return;
    // A small video, one its words wouldn't fit, a feed's (Automatic), or Compact chosen in
    // Options: the round button and its menu only.
    const vr = held ? held.r : video.getBoundingClientRect();
    pill.classList.toggle("compact", compactFor(size, vr.width, vr.height, fullWidth, INSET, isFeed(video)));
    const { r, w } = rects();
    // The pointer on it (or its menu open): it stays where it is, whatever the video does
    // meanwhile. A preview that grows while the pointer is over it and shrinks back when the
    // pointer goes (#560) would otherwise take the button from under the pointer. Grown or
    // shrunk itself meanwhile (its words changed), it keeps its end at the video's edge it was
    // put against; its start instead while the pointer is on its grip or its main part (#2635:
    // a press on the grip just as its quality arrived missed it).
    if (!dragging && pinned && pinned.v === video && (menuOpen || root.matches(":hover"))) {
      const keepRight = grip.matches(":hover") || go.matches(":hover") ? rtl : pinned.end;
      if (w !== pinned.w && keepRight) {
        pinned.left -= w - pinned.w;
        root.style.setProperty("transform", `translate(${Math.round(pinned.left)}px, ${Math.round(pinned.top)}px)`, "important");
      }
      pinned.w = w;
      if (menuOpen) placeMenu(pinned.top, pinned.left, w);
      placeTip(pinned.left, w);
      return;
    }
    // Held for a video gone (#503): where it was, not a corner found anew over what the page
    // shows there now.
    const h = pill.offsetHeight || 30;
    const at = dragging ? dragging.at : held && !chosen ? held.at : spot(r, w, h);
    const p = spotAt(r, w, h, at, INSET, GAP, view());
    const left = p.left;
    // Over the part of the video on screen: one scrolled half out keeps its button in view.
    // Outside the player it is where it fits (spotAt).
    const visTop = Math.max(r.top, 0) + INSET;
    const visBottom = Math.min(r.bottom, innerHeight) - INSET - h;
    const top = p.out ? p.top : Math.min(Math.max(p.top, visTop), Math.max(visTop, visBottom));
    root.style.setProperty("transform", `translate(${Math.round(left)}px, ${Math.round(top)}px)`, "important");
    // Its end against the edge it was put at: the right one, or (outside, at the player's left)
    // its own end.
    const edge = edgeOf(at);
    pinned = { v: video, left, top, w, end: p.out && (edge === "left" || edge === "right") ? edge === "left" : at.x > 0.5 };
    if (menuOpen) placeMenu(top, left, w);
    placeTip(left, w);
    if (dragging && dragging.moved) drawGuide(r, w, h, left, top);
  }

  // Which of its sides is nearer the video's middle: its menu and its tip line up with that one.
  function towardEnd(left, w) {
    const { r } = rects();
    return left + w / 2 > r.left + r.width / 2;
  }

  // The open menu opens below the button, or above it near the bottom of the window, inside the
  // window either way: where neither side has room for it whole, its list of qualities is made
  // shorter (it scrolls) on the side with more room (menuFit).
  function placeMenu(top, left, w) {
    const gap = (pill.offsetHeight || 30) + 6;
    const full = Math.min(rows.scrollHeight, 300, innerHeight * 0.45);
    const fit = menuFit(top, menu.offsetHeight, rows.offsetHeight, full, innerHeight, gap);
    const list = fit.list === null ? "" : `${fit.list}px`;
    if (rows.style.maxHeight !== list) rows.style.maxHeight = list;
    menu.style.top = `${fit.top}px`;
    menu.style.left = towardEnd(left, w) ? `${w - menu.offsetWidth}px` : "0";
  }

  function placeTip(left, w) {
    if (tip.classList.contains("on")) {
      tip.style.top = `${(pill.offsetHeight || 30) + 6}px`;
      tip.style.left = towardEnd(left, w) ? `${w - tip.offsetWidth}px` : "0";
    }
  }

  // While dragging: the track it slides along on its edge (over the player or outside it, through
  // the button's middle from one end of the edge to the other) and the spots it snaps to on it
  // (its ends and its middle), in the button's own coordinates (it sits at `left`, `top`).
  function drawGuide(r, w, h, left, top) {
    const roomX = Math.max(0, r.width - w - 2 * INSET);
    const roomY = Math.max(0, r.height - h - 2 * INSET);
    if (
      !dragging.at.out &&
      roomX > 0 &&
      roomY > 0 &&
      Math.min(dragging.at.x * roomX, (1 - dragging.at.x) * roomX, dragging.at.y * roomY, (1 - dragging.at.y) * roomY) > 20
    ) {
      guide.classList.remove("on");
      return;
    }
    // On the edge it snaps to (over the player, a free spot is between them).
    const edge = edgeOf(dragging.at);
    const at = { ...dragging.at, ...(edge === "left" || edge === "right" ? { x: edge === "left" ? 0 : 1 } : { y: edge === "top" ? 0 : 1 }) };
    const across = edge === "top" || edge === "bottom";
    const anywhere = { width: Infinity, height: Infinity };
    const mid = (f) => {
      const p = spotAt(r, w, h, { ...at, ...(across ? { x: f } : { y: f }) }, INSET, GAP, anywhere);
      return { x: p.left + w / 2 - left, y: p.top + h / 2 - top };
    };
    const [a, b] = [mid(0), mid(1)];
    const line = document.createElement("i");
    line.className = `line ${across ? "h" : "v"}`;
    Object.assign(line.style, across
      ? { left: `${a.x}px`, top: `${a.y - 1}px`, width: `${b.x - a.x}px` }
      : { left: `${a.x - 1}px`, top: `${a.y}px`, height: `${b.y - a.y}px` });
    const spots = [0, 0.5, 1].map((f) => {
      const s = document.createElement("i");
      s.className = "snap";
      const m = mid(f);
      Object.assign(s.style, { left: `${m.x}px`, top: `${m.y}px` });
      return s;
    });
    guide.replaceChildren(line, ...spots);
    guide.classList.add("on");
  }

  // ---- where it sits: plain functions, run as they are by tools/extension/test.mjs. A spot (`at`)
  // is where on the video's edge: x and y from 0 to 1 of the room the video leaves around the
  // button, one of them 0 or 1 (the edge it is on), or `free: true` inside the player (#1923).
  // Outside the player (#1735: a site that covers its player, or draws over where the button would
  // be): `out`, against its `side`.

  // The edge a spot is on (its side outside the player), else the nearest one.
  function edgeOf(at) {
    if (at && at.out && ["top", "bottom", "left", "right"].includes(at.side)) return at.side;
    const d = { left: at.x, right: 1 - at.x, top: at.y, bottom: 1 - at.y };
    return Object.keys(d).reduce((a, b) => (d[a] <= d[b] ? a : b));
  }

  // Snap a free spot (after a drag, or as kept for the site) to its edge when close to one
  // (within 20 px during a drag), else keep free interior placement anywhere over the player
  // (#1923). Outside the player, snap along its side; along the edge, into its corner or middle
  // only within SNAP_PX when the room is known (a drop), else within a share of it (a spot kept
  // before these). A drop's spot is marked `exact`: read back (this tab's own write, a reload) it
  // stays where it was dropped instead of being snapped again by the share. Anything else kept
  // counts as 0.
  function snap(at, roomX, roomY) {
    const n = (v) => Math.min(1, Math.max(0, Number.isFinite(Number(v)) ? Number(v) : 0));
    const free = { x: n(at && at.x), y: n(at && at.y), out: Boolean(at && at.out), side: at && at.side };
    const hasRoom = Number.isFinite(roomX) && Number.isFinite(roomY) && roomX > 0 && roomY > 0;
    const exact = hasRoom || Boolean(at && at.exact);
    if (!free.out) {
      const interior =
        Boolean(at && at.free) ||
        (hasRoom && Math.min(free.x * roomX, (1 - free.x) * roomX, free.y * roomY, (1 - free.y) * roomY) > 20);
      if (interior) return { x: free.x, y: free.y, free: true };
    }
    const edge = edgeOf(free);
    // Into the corner or the middle from this close, in pixels: a share of the player's width
    // was over 100 px on a wide one, so a short drag along its edge went back where it started.
    const SNAP_PX = 12;
    const within = (room, share) => (Number.isFinite(room) && room > 0 ? Math.min(share, SNAP_PX / room) : share);
    const along = edge === "left" || edge === "right" ? roomY : roomX;
    const end = within(along, 0.08);
    const mid = within(along, 0.06);
    const c = (v) => (at && at.exact ? v : v < end ? 0 : v > 1 - end ? 1 : Math.abs(v - 0.5) < mid ? 0.5 : v);
    const out = { ...(free.out && edge === free.side ? { out: true, side: edge } : {}), ...(exact ? { exact: true } : {}) };
    if (edge === "left") return { x: 0, y: c(free.y), ...out };
    if (edge === "right") return { x: 1, y: c(free.y), ...out };
    if (edge === "top") return { x: c(free.x), y: 0, ...out };
    return { x: c(free.x), y: 1, ...out };
  }

  // Where the button's corner goes for a spot, over the video's rectangle `r` (the button `w` by
  // `h`): `inset` inside its edges, or outside it, `gap` from its side. Outside only where it fits
  // in the window (`view`): a player as wide as the window, at its top or in full screen keeps it
  // inside, on that edge. `out`: it is outside.
  function spotAt(r, w, h, at, inset, gap, view) {
    if (at.out) {
      const side = edgeOf(at);
      const alongX = r.left + at.x * Math.max(0, r.width - w);
      const alongY = r.top + at.y * Math.max(0, r.height - h);
      const p =
        side === "top" ? { left: alongX, top: r.top - gap - h }
          : side === "bottom" ? { left: alongX, top: r.bottom + gap }
            : side === "left" ? { left: r.left - gap - w, top: alongY }
              : { left: r.right + gap, top: alongY };
      if (p.left >= 0 && p.top >= 0 && p.left + w <= view.width && p.top + h <= view.height) return { ...p, out: true };
    }
    const roomX = Math.max(0, r.width - w - 2 * inset);
    const roomY = Math.max(0, r.height - h - 2 * inset);
    return { left: r.left + inset + at.x * roomX, top: r.top + inset + at.y * roomY, out: false };
  }

  // The spot a drag has the button at (its corner at `left`, `top`): over the player while its
  // middle is, free (snap puts it on an edge when dropped); else outside it (#1735), on the side
  // it went furthest past for its size (a wide button dragged above a corner goes above it, not
  // beside it).
  function dragAt(r, w, h, left, top, inset) {
    const f = (v) => Math.min(1, Math.max(0, v));
    const cx = left + w / 2;
    const cy = top + h / 2;
    const past = { top: (r.top - cy) / h, bottom: (cy - r.bottom) / h, left: (r.left - cx) / w, right: (cx - r.right) / w };
    const side = Object.keys(past).reduce((a, b) => (past[a] >= past[b] ? a : b));
    if (past[side] > 0) {
      const x = f((left - r.left) / Math.max(1, r.width - w));
      const y = f((top - r.top) / Math.max(1, r.height - h));
      if (side === "top") return { x, y: 0, out: true, side };
      if (side === "bottom") return { x, y: 1, out: true, side };
      if (side === "left") return { x: 0, y, out: true, side };
      return { x: 1, y, out: true, side };
    }
    const roomX = Math.max(0, r.width - w - 2 * inset);
    const roomY = Math.max(0, r.height - h - 2 * inset);
    return { x: roomX ? f((left - r.left - inset) / roomX) : 0, y: roomY ? f((top - r.top - inset) / roomY) : 0 };
  }
  // ---- where it sits: end.

  // ---- showing and hiding ---------------------------------------------------------------------
  // The page's top layer (full screen, a modal <dialog>, an open popover) is drawn over every
  // z-index: a button under it was there, and covered (a lightbox player in a <dialog>). Over a
  // video shown in it, the button goes into the top layer too, as a popover of its own (raised
  // over the video's), inside the video's layer element (a modal dialog makes the rest of the
  // page inert: unclickable).
  function attach() {
    const fs = document.fullscreenElement;
    // Another element in full screen hides this video: so does the button. A <video> in full
    // screen itself can't hold it, and Chrome and Firefox give it every click even under a
    // popover drawn over it: no button there (its player's own full screen has one).
    if (fs && (fs === video || !fs.contains(video))) {
      lower();
      return false;
    }
    const layer = layerOf(video, fs);
    const parent = layer && layer !== video ? layer : document.documentElement;
    if (root.parentNode !== parent) {
      lower();
      parent.appendChild(root);
    }
    if (layer) raise(layer);
    else lower();
    return true;
  }

  // ---- the top layer: from here to its end mark, run as is by tools/extension/test.mjs. The
  // element of the top layer the video `v` is shown in: the full-screen element `fs` (the video
  // itself, or the player holding it), else the nearest modal dialog or open popover around it
  // (across shadow roots); null when it is in none.
  function layerOf(v, fs) {
    if (!v) return null;
    if (fs && (fs === v || fs.contains(v))) return fs;
    for (let n = v, i = 0; n && i < 64; n = upFrom(n), i += 1) {
      try {
        if ((n.localName === "dialog" && n.matches(":modal")) || n.matches(":popover-open")) return n;
      } catch {
        // A browser without these pseudo-classes has no such layer.
      }
    }
    return null;
  }
  // ---- the top layer: end.

  // In the top layer, over `layer` (shown after it: the last shown is drawn on top). Shown again
  // when the layer changed (another dialog, full screen began), so it goes over the new one.
  let raisedOver = null;
  function raise(layer) {
    if (typeof root.showPopover !== "function") return;
    try {
      const open = root.matches(":popover-open");
      if (open && raisedOver === layer) return;
      if (!root.hasAttribute("popover")) root.setAttribute("popover", "manual");
      if (open) root.hidePopover();
      root.showPopover();
      raisedOver = layer;
    } catch {
      // Not in a document that can show it: it stays where it is.
    }
  }
  function lower() {
    raisedOver = null;
    if (typeof root.hidePopover !== "function" || !root.hasAttribute("popover")) return;
    try {
      if (root.matches(":popover-open")) root.hidePopover();
    } catch {
      // Already closed.
    }
    root.removeAttribute("popover");
  }

  // The logo, loaded as the button first shows, never before: a frame's document is loaded once
  // more when a picture in it is, also one no page shows. A site that sends a form into an empty
  // frame it made took that for its server's answer and removed the frame, the form with it: its
  // login button did nothing (#3638).
  function wearLogo() {
    for (const img of shadow.querySelectorAll("img")) if (!img.src) img.src = LOGO;
  }

  function show(v) {
    // Cut off from the extension (updated or removed) and still running (Firefox may leave such
    // a copy going in its own world beside the new one): it goes instead of showing (#336).
    if (!ext.runtime?.id) return teardown();
    const appearing = video !== v || !pill.classList.contains("shown");
    if (video !== v) {
      video = v;
      held = null;
      closeMenu();
      tipOff();
      // What happened is about the video it was clicked on (off on the site is the site's).
      if (status && status.state !== "off") endStatus(true);
      current = null;
    }
    if (hideFullscreen && inFullscreen()) return hide(true);
    if (!showMiniplayer && inMiniplayer(v)) return hide(true);
    if (!attach()) return hide(true);
    lastOver = Date.now();
    pill.classList.remove("faint");
    clearTimeout(hideTimer);
    wearLogo();
    root.style.setProperty("display", "block", "important");
    if (appearing) wearScheme(v);
    const c = describeNow(v);
    const scheduled = lookingFor;
    if (!PRIVATE && !usable(looks.get(c.key))) scheduleLook(v);
    if (pill.dataset.key !== String(c.key) || !fullWidth || lookingFor !== scheduled) {
      pill.dataset.key = String(c.key);
      render();
    }
    position();
    if (!pill.classList.contains("shown")) requestAnimationFrame(() => pill.classList.add("shown"));
    if (!raf) raf = requestAnimationFrame(tick);
  }

  // `now`: at once and whatever has the focus (dismissed, the video gone).
  function hide(now) {
    if (!now && (menuOpen || dragging || keyboardOn())) return;
    pinned = null;
    clearTimeout(lookTimer);
    lookingFor = null;
    resting.leave();
    tipOff();
    if (now) {
      held = null;
      closeMenu();
      shadow.activeElement?.blur();
    }
    pill.classList.remove("shown");
    cancelAnimationFrame(raf);
    raf = 0;
    const was = video;
    // Out of the layout once faded, unless it was shown again meanwhile: a show between this
    // and its frame (the pointer's move landing just after a fullscreen change hid it) adds
    // "shown" only in its next frame, and this would have taken it away under the pointer.
    clearTimeout(hideTimer);
    hideTimer = setTimeout(() => {
      if (!pill.classList.contains("shown") && video === was) root.style.setProperty("display", "none", "important");
    }, now || reduced ? 0 : 140);
  }
  let hideTimer = 0;

  // The same Facebook story URL may stay in the toolbar while the player is replaced.
  // A source object, unlike its empty currentSrc string, distinguishes the two loads.
  const storySources = new WeakMap();
  let storySourceId = 0;
  function storyPlayerKey(v) {
    const object = v.srcObject || v;
    if (!storySources.has(object)) storySources.set(object, ++storySourceId);
    return storySources.get(object) + "-" + (began.get(v) || 0) + "-" + v.duration;
  }

  // What the button sends for `v` (its rectangle `r`): see `download`.
  function describe(v, r) {
    const url = videoPage(v);
    const story = v.localName === "video" && facebookStory(location);
    // What plays: a page's own sound player's <audio> for its box (soundIn).
    const m = mediaOf(v);
    // Its own plain file (not a stream the page assembles, blob:). Not beside a post a big site's
    // reader knows (#689): the app would take the file over the post, its title and qualities.
    const file = /^https?:/i.test(m.currentSrc || "") ? m.currentSrc : "";
    const post = Boolean(url) && url !== location.href && SITES.some((s) => s.hosts.test(siteName(host)));
    // A YouTube player embedded under the page's layer (#1965): its video is another site's, and
    // nothing the page itself plays or wrote is it.
    const embed = Boolean(embeddedYouTube(v));
    return {
      drm: Boolean(m.mediaKeys),
      src: story ? storyFile(file) : post ? "" : file,
      ...(story ? { story, playerKey: storyPlayerKey(m) } : {}),
      // What a player fed by the page plays (a MediaSource's blob:): one per video it plays.
      blob: /^blob:/i.test(m.currentSrc || "") ? m.currentSrc : "",
      // Before it plays (no file, no blob:): the stream its page wrote for it is looked for as
      // its look-up starts (pageStream), not here: this runs as the button follows the pointer.
      page: !embed && !file && !/^blob:/i.test(m.currentSrc || ""),
      ...(embed ? { embed: true } : {}),
      url,
      // The middle of the video: where the background asks the page's own player what it plays.
      at: { x: r.left + r.width / 2, y: r.top + r.height / 2 },
    };
  }

  // The video just went from under the button (#503): what it was, kept. What was taken as the
  // pointer reached the button, when that was a moment ago; else the video as it is now.
  function hold() {
    const now = Date.now();
    const d = entered && entered.v === video && now - entered.t < 1000 ? entered.d : describe(video, lastRect);
    return { r: lastRect, at: chosen ? place : (auto.v === video && auto.at) || place, d, since: now };
  }

  // While shown: follow the video (scrolling, layout); faint when the pointer rests (IDLE_MS) or
  // left the video (LEAVE_MS), and gone FAINT_MS later (fadeState).
  function tick() {
    raf = 0;
    if (!video) return hide(true);
    if (hideFullscreen && inFullscreen()) return hide(true);
    // Opened into the miniplayer while shown (#2652): gone, as over a miniplayer from the start.
    if (!showMiniplayer && inMiniplayer(video)) return hide(true);
    const onButton = root.matches(":hover");
    if (!video.isConnected || !eligible(video)) {
      if (!held && lastRect && !isDismissed(video)) held = hold();
      const r = held && held.r;
      const over =
        r && pointer.x >= r.left && pointer.x <= r.right && pointer.y >= r.top && pointer.y <= r.bottom;
      if (!held || !(onButton || menuOpen || dragging || keyboardOn() || (over && Date.now() - held.since < HOLD_MS))) {
        const was = held;
        held = null;
        video = null;
        // Left after it was held: it fades, as when the pointer leaves a video.
        return was ? hide() : hide(true);
      }
      position();
      raf = requestAnimationFrame(tick);
      return;
    }
    held = null;
    const r = video.getBoundingClientRect();
    const over =
      pointer.x >= r.left && pointer.x <= r.right && pointer.y >= r.top && pointer.y <= r.bottom;
    const now = Date.now();
    if (over) lastOver = now;
    const wanted = onButton || menuOpen || Boolean(dragging) || keyboardOn();
    // Off the video (and not on the button): its early look-up waits no more, as when it went at
    // once (a pass over a preview asks nothing, #1053); the click and the menu still ask.
    if (!over && !wanted && lookingFor) {
      clearTimeout(lookTimer);
      lookingFor = null;
      render();
    }
    // A key on the player with the keyboard's focus counts as the pointer moving over the video
    // (#3015): faint IDLE_MS after the last one, then gone, the pointer resting or away.
    const keyed = playerFocused();
    const sinceMove = now - Math.max(over ? lastMove : 0, keyed ? lastKey : 0);
    const fade = fadeState(wanted, over || keyed, sinceMove, now - lastOver, IDLE_MS, LEAVE_MS, FAINT_MS);
    if (fade === "gone") return hide();
    pill.classList.toggle("faint", fade === "faint");
    position();
    raf = requestAnimationFrame(tick);
  }

  // At most one look per frame, however fast the pointer moves. Only the pointer really moving
  // counts (#741): a browser repeats the last move when the page changes under a still pointer (a
  // player's controls shown on pause or play), and that brought the button back.
  function onMove(e) {
    if (e.clientX === pointer.x && e.clientY === pointer.y) return;
    pointer = { x: e.clientX, y: e.clientY };
    lastMove = Date.now();
    if (!scan) scan = requestAnimationFrame(look);
  }

  function look() {
    scan = 0;
    if (dragging || never || (allowed === false && answered())) return;
    // On the button: it stays with its video, though it may sit over another one (outside its
    // player, #1735, over the next post of a feed).
    if (video && root.matches(":hover")) return;
    // Kept on its video while its menu is open (pointerTarget).
    const v = pointerTarget(videoAt(pointer.x, pointer.y), video, menuOpen);
    if (!v) return;
    if (!answered()) return void ask().then(() => allowed && look());
    show(v);
  }

  // One question at a time; while it is out, the button waits for its answer.
  function ask() {
    if (never) {
      allowed = false;
      return Promise.resolve();
    }
    if (answered()) return Promise.resolve();
    asking = asking || send({ type: "panel" }).then(async (r) => {
      allowed = !never && Boolean(r && r.on);
      if (isSubframe) parentFullscreen = Boolean(r && r.topFullscreen);
      askedAt = Date.now();
      const was = size;
      const wasScale = scale;
      size = sizeMode(r);
      scale = scaleFactor(r);
      if (scale !== wasScale) {
        pill.style.setProperty("--s", String(scale));
        measureFullWidth();
        pinned = null;
      }
      if (allowed && (size !== was || scale !== wasScale) && video) position();
      // Switched off meanwhile: gone now, unless the menu, a drag or its "Turn on" has it in hand.
      if (!allowed && video && !menuOpen && !dragging && !(status && status.state === "off")) {
        video = null;
        hide(true);
      }
      if (allowed && !placed) {
        placed = true;
        try {
          const { positions, videoFilters } = await ext.storage.local.get({ positions: {}, videoFilters: {} });
          if (positions && positions[host]) {
            place = snap(positions[host]);
            chosen = true;
          }
          filter = cleanFilter(videoFilters && videoFilters[host]);
        } catch {
          // Default spot.
        }
      }
    }).finally(() => (asking = null));
    return asking;
  }

  // ---- the hover tip ------------------------------------------------------------------------
  let tipTimer = 0;
  const TIP_MS = 500;
  function tipSoon() {
    clearTimeout(tipTimer);
    tipTimer = setTimeout(() => {
      if (dragging || menuOpen || !root.matches(":hover") || pill.classList.contains("bare")) return;
      tip.classList.add("on");
      if (pinned) placeTip(pinned.left, pill.offsetWidth);
    }, TIP_MS);
  }
  function tipOff() {
    clearTimeout(tipTimer);
    tip.classList.remove("on");
  }
  go.addEventListener("pointerenter", tipSoon);
  pill.addEventListener("pointerleave", tipOff);
  // The pointer on the button (its main part or its menu's arrow): the look-up once it rests
  // there (resting); one that only passes over it asks nothing.
  pill.addEventListener("pointerenter", () => {
    if (video && !PRIVATE) resting.rest(video);
  });
  pill.addEventListener("pointerleave", () => resting.leave());

  // ---- acting ---------------------------------------------------------------------------------
  // The middle of the video: where the background asks the page's own player what it plays.
  // A video with no box on the screen any more (a hover preview the page stopped as the pointer
  // went to the button, #1271: taken out, or hidden in a container of no size) is at no point:
  // its middle would be the window's corner, where YouTube keeps its main player, whose answer
  // is the video watched last, not the preview's. The point it was at when the click was taken
  // (`was`) instead.
  function middle(v, was) {
    const box = v.getBoundingClientRect();
    if (!v.isConnected || !(box.width > 0 && box.height > 0)) return was;
    return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
  }

  // A promise's answer, or {late: true} once `ms` is up.
  const within = (promise, ms) => {
    let timer = 0;
    const late = new Promise((done) => (timer = setTimeout(() => done({ late: true }), Math.max(0, ms))));
    return Promise.race([promise, late]).finally(() => clearTimeout(timer));
  };

  // The click: the best quality its look-up found, started by MDM at once (while the look-up
  // runs, as soon as it ends); the video's own plain file as a file. `row`: a quality of its menu
  // instead. `toWindow`: "All qualities and subtitles…", MDM's Download video window, which is
  // also where a click goes when nothing was found (no look-ups here, yt-dlp missing, a list, an
  // error: the window says so and offers what to do).
  async function download(row, toWindow = false, part = null) {
    if (busy || !video) return;
    busy = true;
    try {
      closeMenu();
      tipOff();
      // Asked now, not kept: one <video> plays many videos at the same address (a feed's
      // previews). A video gone from under the button: what it played then (#503).
      const d = held ? held.d : describe(video, video.getBoundingClientRect());
      // Encrypted (DRM): no tool can save it; it says so rather than send it.
      if (d.drm) return render();
      const og = location.href === landedAt ? document.querySelector('meta[property="og:title"]')?.content : "";
      const title = (og || document.title || "").trim();
      const domSubs = domSubtitles(video);
      const asked = { src: d.src, title, url: d.url, at: d.at, ...(d.embed ? { embed: true } : {}), ...(part === null ? {} : { part }), ...(domSubs.length ? { subs: domSubs } : {}) };
      const j = { video, src: mediaOf(video).currentSrc || "", href: location.href, asked, row, toWindow };
      const c = { v: video, d, key: lookKey(d) };
      let l = lookOf(c);
      if (row && (!l || l.picked || l.state !== "ready" || !row.token || row.token !== l.token)) return setStatus({ state: "warn", text: t("video_choice_expired") }, 9000);
      setStatus({ state: "sending", text: t("video_sending") });
      // Never give yt-dlp the story tray address, even through "All qualities" or on a
      // change of story while the lookup was pending.
      if (d.story && d.url !== location.href) return setStatus({ state: "warn", text: t("video_choice_expired") }, 7000);
      if (d.story && !d.src) {
        l = startLook(c, true);
        if (l?.state === "pending") await within(l.done, LOOKUP_MS);
        if (j.href !== location.href || j.video.currentSrc !== j.src || j.video.mediaKeys || !j.video.isConnected ||
            d.playerKey !== storyPlayerKey(j.video)) {
          return setStatus({ state: "warn", text: t("video_choice_expired") }, 7000);
        }
        if (!l?.file && !l?.storyUrl && !l?.storyStream) {
          return setStatus({ state: "warn", text: t(l?.conflict ? "video_unnamed" : "video_no_choices"),
            acts: [["retry", t("video_retry")]], again: { toWindow } }, 9000);
        }
        // A look-up kept too long was made again: the row's number is a place in the old list.
        if (row && (l.state !== "ready" || row.token !== l.token)) return setStatus({ state: "warn", text: t("video_choice_expired") }, 9000);
      }
      // What the tab played for it (#1092) goes to the window too: the page has nothing.
      if (toWindow) return await useWindow(playedJob(j, l));
      if (l && l.file) return await useWindow(playedJob(j, l), { direct: true, words: qualityName(l, t) });
      if (!usable(l) || l.state === "busy") l = startLook(c, true);
      if (!l) return await useWindow(playedJob(j, l));
      if (l.state === "pending") await within(l.done, LOOKUP_MS);
      // A file the tab played, found as the look-up ended (#1092).
      if (l.file) return await useWindow(playedJob(j, l), { direct: true, words: qualityName(l, t) });
      const a = lookupAction(l, t);
      if (a.act === "flash") return showFlash(a, l);
      // The post a video in a feed sits in, which can't be looked up from here (#689): opening
      // the post is the user's step ("Open post"; the menu's "All qualities…" still has the window).
      if (a.act !== "offer" && l.post && l.state === "failed") return showFlash({ kind: "warn", text: t("video_open_post") }, l);
      if (a.act !== "offer") return await useWindow(playedJob(j, l));
      // Subtitles only (#2731): the video's subtitles alone, as the window's choice saves them;
      // only from a look-up whose app said it can (an older MDM's never does).
      if (row && row.subsOnly) {
        if (!subsOnlyOffered(l)) return setStatus({ state: "warn", text: t("video_choice_expired") }, 9000);
        return await pick(j, l, SUBS_ONLY_CHOICE, true);
      }
      // Thumbnail only (#3524): the video's picture alone, the same way.
      if (row && row.thumbOnly) {
        if (!thumbOnlyOffered(l)) return setStatus({ state: "warn", text: t("video_choice_expired") }, 9000);
        return await pick(j, l, THUMB_ONLY_CHOICE, false, true);
      }
      const choices = l.choices;
      const i = row ? row.choice : choices.indexOf(bestOf(l));
      if (!Number.isInteger(i) || i < 0 || i >= Math.min(choices.length, 100)) return setStatus({ state: "err", text: t("video_no_answer") });
      return await pick(j, l, i);
    } finally {
      busy = false;
    }
  }

  // The click `j` with what the tab played for its video (#1092, `l.played`): a file as the video's
  // own (`src`), a stream for the window.
  function playedJob(j, l) {
    if (l?.storyStream) return { ...j, asked: { ...j.asked, src: l.storyStream } };
    if (l?.storyUrl) return { ...j, asked: { ...j.asked, url: l.storyUrl, ...(l.asked.storyReel ? { storyReel: true } : {}) } };
    if (!l || !l.played) return j;
    return { ...j, asked: { ...j.asked, ...(l.file ? { src: l.played } : {}), played: l.played } };
  }

  // The place a Subtitles only pick names (#2731, mdm_ipc::SUBS_ONLY_CHOICE): beyond every menu's
  // list, so an MDM that doesn't know `subsOnly` refuses it rather than download a quality.
  const SUBS_ONLY_CHOICE = 1048576;
  // The same for a Thumbnail only pick (#3524, mdm_ipc::THUMB_ONLY_CHOICE).
  const THUMB_ONLY_CHOICE = 1048577;

  // The menu's "Subtitles only" (#2731): once the look-up found subtitles to save alone, as the
  // app says (`subs_only`; an older app never says so, and before the look-up ends it isn't
  // known), never for a plain file the tab played.
  function subsOnlyOffered(look) {
    return Boolean(look && look.state === "ready" && look.subs_only === true && look.token && !look.file);
  }

  // The menu's "Thumbnail only" (#3524): once the look-up found a picture of the video, as the app
  // says (`thumb_only`), under the same conditions.
  function thumbOnlyOffered(look) {
    return Boolean(look && look.state === "ready" && look.thumb_only === true && look.token && !look.file);
  }

  // A quality the look-up offered: MDM downloads it without opening the browser's window.
  // `subsOnly` (#2731): the video's subtitles alone instead, in the language picked among the
  // menu's subtitles, else the one MDM picks (the interface's, the video's own, the first).
  // `thumbOnly` (#3524): its picture alone.
  async function pick(j, l, i, subsOnly = false, thumbOnly = false) {
    if (thumbOnly ? !thumbOnlyOffered(l) : subsOnly ? !subsOnlyOffered(l) : !l.token || l.picked || !(i >= 0 && i < Math.min(l.choices.length, 100))) return;
    if (l.picked) return;
    l.picked = true;
    // A chip's choice only to an app that showed them (`subs_only`, fillFilters).
    const subs = l.subs_only === true && Array.isArray(l.subtitles) && l.subtitles.length;
    const subMsg = thumbOnly
      ? { type: "video-pick", token: l.token, choice: i, thumbOnly: true }
      : subsOnly
      ? { type: "video-pick", token: l.token, choice: i, subsOnly: true, ...(subs && subPick ? { subLang: subPick, ...(subPickAuto ? { subAuto: true } : {}) } : {}) }
      : subs && subPick !== undefined
        ? { type: "video-pick", token: l.token, choice: i, subLang: subPick, ...(subPick && subPickAuto ? { subAuto: true } : {}) }
        : { type: "video-pick", token: l.token, choice: i };
    const reply = await within(send(subMsg), LOOKUP_MS);
    if (!reply || reply.late || (reply.ok === false && !reply.lookup && !reply.gone)) {
      l.picked = false;
      return setStatus({ state: "err", text: t("video_no_answer") });
    }
    if (reply.fallback) {
      l.picked = false;
      return await useWindow(playedJob(j, l));
    }
    const s = replyState(reply);
    if (!s) { l.picked = false; return endStatus(true); }
    const a = lookupAction(s, t, true);
    if (a.act === "flash") {
      if (s.state === "busy") l.picked = false;
      return showFlash(a, l, thumbOnly ? t("video_thumb_only") : subsOnly ? t("video_subs_only") : qualityName(l.choices[i], t));
    }
    if (s.state === "busy") {
      l.picked = false;
      return setStatus({ state: "warn", text: t("video_busy") }, 9000);
    }
    return await useWindow(playedJob(j, l));
  }

  // What a look-up or a choice came to, on the button: green with "Show", grey "off" with "Turn
  // on", amber for the user's step ("Open post" when the post's page is known).
  function showFlash(a, l, words = "") {
    if (a.kind === "ok") {
      lastShow = (l && l.show) || "";
      return setStatus({ state: "sent", text: a.text, sub: words, acts: lastShow ? [["show", t("video_show")]] : [] }, 6000);
    }
    if (a.kind === "off") return offStatus();
    return setStatus({ state: "warn", text: a.text, acts: l && l.post ? [["post", t("video_open_post_button")]] : [], post: l && l.post }, 7000);
  }

  // Off on this site (its "Never on" chosen, or Options keep it off here): grey, with "Turn on".
  function offStatus() {
    setStatus({ state: "off", text: t("video_off"), acts: [["on", t("video_turn_on")]] }, 6000);
  }

  // Where a part starts when "Download a part from here..." is chosen (#1662): the player's time
  // now, in whole seconds; 0 for a video not played yet or one whose time can't be read.
  function partFrom(v) {
    const now = Number(v && v.currentTime);
    return Number.isFinite(now) && now > 0 ? Math.floor(now) : 0;
  }

  // The click as it always was: the app's Download video window for this video, once per click;
  // or (`direct`) the video's own plain file, downloaded by MDM as a file at once.
  async function useWindow(j, { direct = false, words = "" } = {}) {
    if (!firstWindow(j)) return;
    // Where the video is now, for the background to ask the page's player there.
    const r = await send({ type: "video", ...j.asked, ...(direct ? { direct: true } : {}), at: middle(j.video, j.asked.at) });
    if (r.gone) return;
    if (r.ok) {
      lastShow = r.show || "";
      return direct
        ? setStatus({ state: "sent", text: t("video_sent"), sub: words, acts: lastShow ? [["show", t("video_show")]] : [] }, 6000)
        : setStatus({ state: "sent", text: t("video_sent") }, 2600);
    }
    if (r.why === "options") return offStatus();
    if (r.why === "unnamed" || r.why === "feed") return showFlash({ kind: "warn", text: t(r.why === "unnamed" ? "video_unnamed" : "video_open_post") }, null);
    // MDM isn't there or didn't start: red, with the way to get it and another try.
    setStatus({ state: "err", text: t("video_no_answer"), acts: [["get", t("video_get_mdm")], ["retry", t("video_retry")]], again: { row: j.row, toWindow: j.toWindow } }, 9000);
  }

  // A status's buttons: "Show", "Open post", "Get MDM", "Retry", "Turn on". Only the user's own.
  let lastShow = "";
  acts.addEventListener("click", async (e) => {
    if (!e.isTrusted) return;
    const name = e.target.closest("[data-act]")?.dataset.act;
    const s = status;
    if (!name || !s) return;
    if (name === "show" && lastShow) {
      send({ type: "show-download", address: lastShow });
      endStatus(true);
    } else if (name === "post" && s.post) {
      send({ type: "open-post", url: s.post });
      endStatus(true);
    } else if (name === "get") {
      send({ type: "get-mdm" });
    } else if (name === "retry") {
      endStatus(true);
      download(s.again && s.again.row, Boolean(s.again && s.again.toWindow));
    } else if (name === "on") {
      never = false;
      allowed = null;
      askedAt = 0;
      await send({ type: "show-site" });
      endStatus(true);
    }
  });

  // ---- the menu -------------------------------------------------------------------------------
  // The video's qualities as its look-up found them: "Download best" first, then one numbered
  // line per quality (video, the picture alone, then sound); MDM's whole window; hiding and
  // settings. Filled as it opens and again when the look-up ends.
  function fillMenu() {
    const c = video ? describeNow(video) : null;
    // Another video: its subtitle pick is not this one's.
    if (((c && c.key) || "") !== subKey) {
      subKey = (c && c.key) || "";
      subPick = undefined;
      subPickAuto = false;
    }
    const look = lookOf(c);
    item("subs").hidden = !subsOnlyOffered(look);
    item("thumb").hidden = !thumbOnlyOffered(look);
    const site = host.replace(/^www\./, "");
    $(".mh .t").textContent = String((look && look.title) || document.title || "").slice(0, 200);
    $(".mh .s").textContent = headerLine("", video && mediaOf(video).duration, site);
    rows.replaceChildren();
    filters.replaceChildren();
    filters.hidden = true;
    note.hidden = true;
    note.classList.remove("warn");
    note.replaceChildren();
    const best = bestOf(look);
    if (look && look.file) {
      rows.append(topRow(best, { file: true }));
    } else if (look && look.state === "pending") {
      // Looking: the best already takes a click; its lines come when it ends.
      say(t("video_looking"));
      rows.append(topRow(null, {}));
      for (let i = 0; i < 3; i += 1) {
        const s = document.createElement("div");
        s.className = "skrow";
        s.setAttribute("aria-hidden", "true");
        rows.append(s);
      }
    } else if (look && look.state === "ready" && Array.isArray(look.choices) && look.choices.length) {
      // The site's filter (#1735): its chips, and only the qualities it keeps.
      const m = menuLines(look);
      fillFilters(m.kept, look);
      rows.append(topRow(m.top, { choice: m.choice }));
      let n = 0;
      for (const { kind, words, shown } of m.sections) {
        const cap = document.createElement("div");
        cap.className = "cap";
        cap.dataset.kind = kind;
        cap.textContent = words;
        rows.append(cap);
        for (const i of shown) rows.append(row(m.choices[i], i, (n += 1), m.choices[i] === m.top));
      }
      tell(noticeOf(look));
    } else if (look) {
      // What the look-up came to, in its words; the window does the rest.
      const a = lookupAction(look, t);
      if (a.act === "say" || a.act === "flash") say(a.text, a.detail);
      tell(noticeOf(look));
    }
    if (menuOpen) position();
  }

  // What the menu lists of a found look-up `look` (fillMenu, and the toolbar popup's list,
  // popupMenu: one list, two places): the site's filter as it applies (`kept`, filterChoices'),
  // "Download best" (`top`, the best the filter keeps, at `choice` in the app's list) and each
  // kind's lines under its caption (`sections`: places in the app's list, the picture with its
  // sound, the picture alone, then the sound).
  const SECTIONS = [["video", "video_tab_video"], ["silent", "video_filter_silent"], ["audio", "video_tab_audio"]];
  function menuLines(look) {
    const choices = look.choices.slice(0, 100);
    const kept = filterChoices(choices, filter);
    const keep = new Set(kept.keep);
    const top = bestOf({ state: "ready", choices: kept.keep.map((i) => choices[i]) }) || bestOf(look);
    const groups = groupChoices(choices, 100);
    const sections = [];
    for (const [kind, words] of SECTIONS) {
      const shown = groups[kind].filter((i) => keep.has(i));
      if (shown.length) sections.push({ kind, words: t(words), shown });
    }
    return { choices, kept, top, choice: choices.indexOf(top), sections };
  }

  // The filters' chips (#1735) for what filterChoices made of this video's qualities (`f`): what it
  // lists (when it has two kinds or more), its file types and its codecs (where they differ). Each
  // group: { dim (a filter's part), label, named (its label shown), chips: [{ value, words, on }] }.
  // Words as text only, wherever they are shown.
  function filterGroups(f) {
    const group = (dim, label, values, named) => (values.length ? { dim, label, named, chips: values.map(([value, words]) => ({ value, words, on: f[dim] === value })) } : null);
    const any = (list) => (list.length ? [["", t("video_filter_all")], ...list.map((x) => [x, x])] : []);
    const words = { all: "video_filter_all", video: "video_tab_video", silent: "video_filter_silent", audio: "video_filter_audio" };
    return [
      group("kind", t("video_filter_kind"), f.kinds.map((k) => [k, t(words[k])]), false),
      group("type", t("video_filter_type"), any(f.types), true),
      group("codec", t("video_filter_codec"), any(f.codecs), true),
    ].filter(Boolean);
  }

  // The menu's chips (filterGroups), as buttons; then the video's subtitles (`look`, the video's
  // look-up: its `subtitles` and the app's `default_sub`), as they were. `look` is passed in:
  // the page's own `look()` (the pointer's scan) is another thing, and has no subtitles.
  function fillFilters(f, look) {
    const made = filterGroups(f).map(({ dim, label, named, chips }) => {
      const g = document.createElement("div");
      g.className = "fg";
      g.setAttribute("role", "group");
      g.setAttribute("aria-label", label);
      if (named) g.append(span("fl", label));
      for (const { value, words, on } of chips) {
        const b = document.createElement("button");
        b.type = "button";
        b.className = "fc";
        b.setAttribute("role", "menuitemradio");
        b.setAttribute("aria-checked", String(on));
        b.dataset.filter = dim;
        b.dataset.value = value;
        b.textContent = words;
        g.append(b);
      }
      return g;
    });
    // The video's subtitles: one chip each, and "None"; the pick goes with the quality chosen.
    // Only from an app that says `subs_only` (0.6.1 on, #2731): an older one's host turns
    // "None" into Options' subtitles, so with it the menu stays as it was, without chips.
    const subs = look && look.subs_only === true && Array.isArray(look.subtitles) ? look.subtitles : [];
    if (subs.length) {
      const g = document.createElement("div");
      g.className = "fg";
      g.setAttribute("role", "group");
      g.className = "fg subs";
      g.setAttribute("aria-label", t("video_subs"));
      g.append(span("fl", t("video_subs")));
      // The app's preselection (snake_case, as it sends every field): what it saves when no chip
      // is clicked, so the chip shown checked is what a quality's click takes.
      const active = subPick !== undefined ? subPick : typeof look.default_sub === "string" ? look.default_sub : "";
      const addSub = (code, label, automatic = false) => {
        const b = document.createElement("button");
        b.type = "button";
        b.className = "fc";
        b.setAttribute("role", "menuitemradio");
        b.setAttribute("aria-checked", String(active === code));
        b.dataset.sub = code;
        if (automatic) b.dataset.auto = "1";
        b.textContent = label;
        g.append(b);
      };
      addSub("", t("video_sub_none"));
      for (const s of subs) {
        if (!s || typeof s.code !== "string" || !s.code) continue;
        addSub(s.code, String(s.label || s.code), Boolean(s.automatic));
      }
      made.push(g);
    }
    filters.replaceChildren(...made);
    filters.hidden = !made.length;
  }

  // A filter's chip chosen (in the menu or the toolbar popup): kept for the site (forgotten when
  // it lists everything), the menu filled again. Another kind starts with any type and codec.
  function applyFilter(dim, value) {
    filter = cleanFilter({ ...filter, ...(dim === "kind" ? { type: "", codec: "" } : {}), [dim]: value });
    const all = !filter.type && !filter.codec && filter.kind === "all";
    remember("videoFilters", all ? null : filter);
    fillMenu();
  }
  // ...in the menu: the keyboard on the same chip.
  function setFilter(dim, value) {
    applyFilter(dim, value);
    const same = [...filters.querySelectorAll(".fc")].find((b) => b.dataset.filter === dim && b.dataset.value === String(value));
    focusItem(same || rows.querySelector("button.sel") || menuItems()[0]);
  }

  // The menu's message (plain text), with the app's own words under it.
  function say(text, detail) {
    note.textContent = text;
    if (detail) {
      const why = document.createElement("span");
      why.className = "why";
      why.textContent = String(detail).slice(0, 400);
      note.append(why);
    }
    note.hidden = !text;
  }

  // The app's word on what the look-up lacked (noticeOf), above the qualities, with its help
  // page's link; under the menu's own message when it has one.
  function tell(n) {
    if (!n) return;
    const words = document.createElement("span");
    words.className = "why";
    words.textContent = n.text;
    if (note.hidden) {
      note.replaceChildren();
      words.className = "";
    }
    note.append(words);
    if (n.link) {
      const a = document.createElement("a");
      a.href = n.url;
      a.target = "_blank";
      a.rel = "noopener noreferrer";
      a.textContent = n.link;
      note.append(document.createElement("br"), a);
    }
    note.classList.add("warn");
    note.hidden = false;
  }

  const span = (cls, text) => {
    const s = document.createElement("span");
    s.className = cls;
    s.textContent = text;
    return s;
  };

  // A quality's words on its line: "1080p", "MP4 · AV1 · 60 fps"; the sound's "MP3", "320 kbps", and
  // the sound as the site sends it "128 kbps · original" (just "original" when its rate isn't said).
  function lineWords(c, t) {
    if (c && c.audio === true) {
      const rate = Number(c.kbps) > 0 ? `${Math.round(c.kbps)} kbps` : /\bVBR\b/.test(String(c.label || "")) ? "VBR" : "";
      return { q: String(c.ext || "").toUpperCase(), f: [rate, c.original === true ? t("video_original") : ""].filter(Boolean).join(" · ") };
    }
    return { q: qualityName(c, t), f: qualityMeta(c, t) };
  }

  // The first line: what one click downloads ("Download best · 1080p MP4 · AV1 · 412 MB"),
  // chosen as the list opens.
  function topRow(c, { choice, file }) {
    const b = document.createElement("button");
    b.type = "button";
    b.setAttribute("role", "menuitem");
    b.className = "top sel";
    if (Number.isInteger(choice) && choice >= 0) { b.dataset.choice = String(choice); b.dataset.token = (lookOf(video ? describeNow(video) : null) || {}).token || ""; }
    else b.dataset.row = file ? "file" : "best";
    const mi = span("mi", "");
    mi.append(arrowIcon.cloneNode(true));
    // The name, type and codec (its frame rate is on its line below, #1465); all its words in its
    // tip, as a long language's "Download best" leaves little room.
    const what = c ? qualityWords(c, t, true) : "";
    if (c) b.title = qualityWords(c, t);
    b.append(mi, span("lead", t("video_download_best")), span("f", what), span("z", c ? choiceSize(c, lang) : ""));
    return b;
  }
  const arrowIcon = $(".tpl svg");

  // A quality's line: its number, its name, its type and frame rate (the best marked), its size;
  // all as text.
  function row(c, choice, n, best) {
    const b = document.createElement("button");
    b.type = "button";
    b.setAttribute("role", "menuitem");
    b.dataset.choice = String(choice);
    b.dataset.token = (lookOf(video ? describeNow(video) : null) || {}).token || "";
    const { q, f } = lineWords(c, t);
    const fs = span("f", f);
    if (best) fs.append(span("best", t("video_best")));
    if (c && c.compatible === true) b.title = String(c.label ?? "").slice(0, 200);
    b.append(span("n", String(n)), span("q", q), fs, span("z", rowText(c, lang).size));
    return b;
  }

  // The menu's items the arrows go through.
  const menuItems = () => [...menu.querySelectorAll("button")].filter((b) => !b.hidden);
  function focusItem(b) {
    if (!b) return;
    b.focus();
    // The line the arrows are on is the one Enter downloads.
    if (rows.contains(b)) for (const r of rows.querySelectorAll("button")) r.classList.toggle("sel", r === b);
  }

  function openMenu() {
    if (pill.classList.contains("bare")) return;
    tipOff();
    // Its look-up, when none was asked yet (the menu opened at once), or asked again when the app
    // was too busy for it before.
    if (video) startLook(describeNow(video), true);
    menuOpen = true;
    // Back to its corner, once it was moved on this site.
    item("home").hidden = !chosen;
    fillMenu();
    menu.classList.add("open");
    more.setAttribute("aria-expanded", "true");
    lastMove = Date.now();
    position();
    // On the chosen line ("Download best"), else the first item.
    focusItem(rows.querySelector("button.sel") || menuItems()[0]);
  }

  function closeMenu() {
    if (!menuOpen) return;
    const back = menu.contains(shadow.activeElement);
    menuOpen = false;
    menu.classList.remove("open");
    more.setAttribute("aria-expanded", "false");
    // The keyboard's focus back on its button, not lost with the menu.
    if (back) more.focus();
  }

  // An item of the menu, clicked or by key.
  function runItem(b) {
    if (!b) return;
    if (b.dataset.sub !== undefined) {
      subPick = b.dataset.sub;
      subPickAuto = b.dataset.auto === "1";
      fillMenu();
      const same = [...filters.querySelectorAll(".fc")].find((x) => x.dataset.sub === String(subPick));
      focusItem(same || rows.querySelector("button.sel") || menuItems()[0]);
      return;
    }
    if (b.dataset.filter !== undefined) return setFilter(b.dataset.filter, b.dataset.value || "");
    if (b.dataset.choice !== undefined) return download({ choice: Number(b.dataset.choice), token: b.dataset.token });
    if (b.dataset.row !== undefined) return download();
    run(b.dataset.act);
  }

  menu.addEventListener("click", (e) => {
    if (!e.isTrusted) return;
    runItem(e.target.closest("button"));
  });

  async function run(act) {
    if (act === "window") return download(null, true);
    // #1662: the app's window with Part ticked, From where the video is now.
    if (act === "part") return download(null, true, partFrom(mediaOf(video)));
    if (act === "subs") return download({ subsOnly: true, token: (lookOf(video ? describeNow(video) : null) || {}).token || "" });
    if (act === "thumb") return download({ thumbOnly: true, token: (lookOf(video ? describeNow(video) : null) || {}).token || "" });
    if (act === "fullscreen") {
      hideFullscreen = !hideFullscreen;
      syncFullscreenItem();
      try {
        ext.storage.local.set({ hideVideoFullscreen: hideFullscreen }).catch(() => {});
      } catch {
        // Without storage: kept for this page.
      }
      if (hideFullscreen && inFullscreen()) hide(true);
      return;
    }
    closeMenu();
    if (act === "hide") return hideHere();
    if (act === "home") {
      place = HOME;
      chosen = false;
      auto = { v: null, at: null, t: 0 };
      pinned = null;
      remember("positions", null);
      lastMove = Date.now();
      return position();
    }
    if (act === "never") {
      never = true;
      allowed = false;
      send({ type: "hide-site" });
      // Said, with its way back, for a moment; then gone from this site.
      offStatus();
      return;
    }
    if (act === "settings") send({ type: "options" });
  }

  function hideHere() {
    closeMenu();
    held = null;
    if (!video) return;
    dismiss(video);
    video = null;
    hide(true);
  }

  more.addEventListener("click", (e) => {
    if (!e.isTrusted) return;
    menuOpen ? closeMenu() : openMenu();
  });
  // ✕: hidden on this video.
  closeX.addEventListener("click", (e) => {
    if (!e.isTrusted) return;
    hideHere();
  });

  // The pointer reached the button: what the video plays now, kept in case the page stops it for
  // that (a hover-to-play preview, #503).
  root.addEventListener("pointerenter", () => {
    // Reached as it was fading out (gone a moment later): whole again, not taken away from under
    // the pointer with its menu about to open.
    if (video && !pill.classList.contains("shown")) show(video);
    if (video && !held && video.isConnected && eligible(video)) {
      entered = { v: video, d: describe(video, video.getBoundingClientRect()), t: Date.now() };
    }
  });

  // Keys (only the user's own, never ones a page script makes up): in the menu the arrows, Home
  // and End move, Enter and Space pick, Escape closes it; on the button ↓ opens the menu and
  // Escape hides it on this video. Each stops there: a key the button used is not the page's too
  // (a player's Space and arrows would pause it and change its volume behind the menu).
  shadow.addEventListener("keydown", (e) => {
    if (!e.isTrusted) return;
    const focused = shadow.activeElement;
    const inMenu = menuOpen && focused && menu.contains(focused);
    if (e.key === "Escape" && menuOpen) {
      closeMenu();
      more.focus();
      e.preventDefault();
      e.stopPropagation();
    } else if (e.key === "Escape" && focused && pill.contains(focused)) {
      hideHere();
      e.preventDefault();
      e.stopPropagation();
    } else if (inMenu && focused !== menu && (e.key === "Enter" || e.key === " ")) {
      // The focused item, whatever the browser does with a key on a button.
      runItem(focused);
      e.preventDefault();
      e.stopPropagation();
    } else if (menuOpen && ["ArrowDown", "ArrowUp", "Home", "End"].includes(e.key)) {
      const items = menuItems();
      focusItem(items[moveIn(items.indexOf(focused), items.length, e.key)]);
      e.preventDefault();
      e.stopPropagation();
    } else if (!menuOpen && e.key === "ArrowDown" && (focused === go || focused === more)) {
      openMenu();
      e.preventDefault();
      e.stopPropagation();
    }
  });

  // Its grip moves it (#2635); its main part only downloads (a click, a tap, Enter or Space).
  // Only the user's own presses, clicks and keys (never events a page script makes up).
  grip.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || !video || dragging || !e.isTrusted) return;
    tipOff();
    // Where in the button it was taken (wherever it is: over the player, outside it, or moved up
    // into the part of the video on screen).
    const box = pill.getBoundingClientRect();
    dragging = {
      id: e.pointerId,
      startX: e.clientX,
      startY: e.clientY,
      dx: e.clientX - box.left,
      dy: e.clientY - box.top,
      at: chosen ? place : auto.at || place,
      moved: false,
    };
    grip.setPointerCapture(e.pointerId);
    e.preventDefault();
  });
  // The button under the pointer at `e` (where the pointer is, less where in the button it was
  // taken).
  const follow = (e) => {
    const { r, w, h } = rects();
    dragging.at = dragAt(r, w, h, e.clientX - dragging.dx, e.clientY - dragging.dy, INSET);
    position();
  };
  // At most one move per frame, the pointer's last: a pointer sends more moves than frames, and
  // each one measured the page again (slow on a page as big as YouTube's), so the button fell
  // behind the pointer.
  grip.addEventListener("pointermove", (e) => {
    if (!dragging || e.pointerId !== dragging.id) return;
    if (!dragging.moved && Math.hypot(e.clientX - dragging.startX, e.clientY - dragging.startY) < DRAG_PX) return;
    if (!dragging.moved) {
      dragging.moved = true;
      closeMenu();
      pill.classList.add("dragging");
    }
    dragging.last = { clientX: e.clientX, clientY: e.clientY };
    if (!dragging.frame) {
      dragging.frame = requestAnimationFrame(() => {
        if (!dragging || !dragging.last) return;
        dragging.frame = 0;
        follow(dragging.last);
      });
    }
  });
  const endDrag = (e) => {
    if (!dragging || e.pointerId !== dragging.id) return;
    if (dragging.frame) cancelAnimationFrame(dragging.frame);
    // Dropped where the pointer let go, not where the last frame had it.
    if (dragging.moved && e.type === "pointerup") follow(e);
    const d = dragging;
    dragging = null;
    pill.classList.remove("dragging");
    guide.classList.remove("on");
    // Taken and let go without moving: nothing (the grip is no button).
    if (!d.moved) return;
    const { roomX, roomY } = rects();
    place = snap(d.at, roomX, roomY);
    chosen = true;
    // It snaps to its spot although the pointer is still on it (#560's pin is for a video
    // that changes under a still pointer, not for the user's own move).
    pinned = null;
    position();
    lastMove = Date.now();
    remember("positions", place);
  };

  // Kept for this site in the add-on's own storage (its spot, its menu's filter), the 200 sites
  // used last only; `value` null forgets the site. Not in a private window: it would keep the
  // site's name.
  function remember(key, value) {
    if (PRIVATE) return;
    try {
      ext.storage.local
        .get({ [key]: {} })
        .then((got) => {
          const all = got[key] && typeof got[key] === "object" ? got[key] : {};
          delete all[host];
          if (value !== null) all[host] = value;
          const sites = Object.keys(all);
          for (const s of sites.slice(0, Math.max(0, sites.length - 200))) delete all[s];
          return ext.storage.local.set({ [key]: all });
        })
        .catch(() => {});
    } catch {
      teardown();
    }
  }
  grip.addEventListener("pointerup", endDrag);
  grip.addEventListener("pointercancel", endDrag);
  grip.addEventListener("lostpointercapture", endDrag);
  // The quality one click gets (a status's own buttons do the rest): a mouse's click, a tap, or
  // Enter / Space on the keyboard.
  go.addEventListener("click", (e) => {
    if (e.isTrusted && !pill.classList.contains("bare")) download();
  });

  // ---- wiring -----------------------------------------------------------------------------------
  const isDriveHost = typeof location !== "undefined" && /(^|\.)(?:drive|docs)\.google\.com$/.test(location.hostname);
  const isDriveTop = typeof window !== "undefined" && window === window.top && isDriveHost;
  const isDriveViewer =
    typeof window !== "undefined" &&
    isDriveHost &&
    (window === window.top || /\/viewer\/main\b/.test(location.pathname) || /\/file\/d\/[^/]+\/preview/.test(location.pathname));
  const isDriveFrame =
    typeof window !== "undefined" &&
    window !== window.top &&
    typeof location !== "undefined" &&
    ((location.hostname === "youtube.googleapis.com" &&
      (/[?&](?:driveid|docid)=/.test(location.search) || /[?&]ps=docs\b/.test(location.search))) ||
      (isDriveHost && /\/file\/d\/[^/]+\/preview/.test(location.pathname)));

  let lastFrameMove = 0;
  function onFrameMove() {
    const now = Date.now();
    if (now - lastFrameMove < 80) return;
    lastFrameMove = now;
    send({ type: "drive-frame-pointer" });
  }

  function onDriveFramePointer(m) {
    if (m && m.type === "drive-frame-pointer") {
      lastMove = Date.now();
      if (!video) {
        const frame = [...siteVideos()].find(eligible);
        if (frame) {
          const r = frame.getBoundingClientRect();
          pointer = { x: r.left + r.width / 2, y: r.top + r.height / 2 };
          show(frame);
        }
      } else if (!pill.classList.contains("shown")) {
        show(video);
      }
    }
  }

  const FULLSCREEN_EVENTS = ["fullscreenchange", "webkitfullscreenchange", "mozfullscreenchange"];
  const onFullscreenChange = () => {
    if (!isSubframe) {
      send({
        type: "top-fullscreen",
        on: Boolean(document.fullscreenElement || document.webkitFullscreenElement || document.mozFullScreenElement),
      });
    }
    if (!video) return;
    // Entering full screen: out of the way at once, as the player's own controls are; the
    // pointer's next move brings it back. Leaving it: shown again, as before.
    if (inFullscreen()) hide(true);
    else show(video);
  };
  function onTopFullscreen(m) {
    if (m && m.type === "top-fullscreen") {
      parentFullscreen = Boolean(m.on);
      if (!video) return;
      if (inFullscreen()) hide(true);
      else show(video);
    }
  }

  // ---- the toolbar popup's qualities (#1735, #1747): the menu's own lines for the page's video,
  // for the popup (one of the extension's own pages, never a web page) to show; its chips and its
  // picks done here, as the menu does them. One list in two places: menuLines, filterGroups.

  // The video the popup is about: the button's, else the page's biggest on the screen worth a
  // button (a playing one before a paused one). None in a frame without one: another frame answers.
  function pageVideo() {
    if (video && video.isConnected && eligible(video)) return video;
    let found = null;
    let most = 0;
    for (const v of videos) {
      if (!eligible(v)) continue;
      const r = v.getBoundingClientRect();
      const w = Math.max(0, Math.min(r.right, innerWidth) - Math.max(r.left, 0));
      const h = Math.max(0, Math.min(r.bottom, innerHeight) - Math.max(r.top, 0));
      const area = w * h * (v.paused ? 1 : 4);
      if (area > most) {
        most = area;
        found = v;
      }
    }
    return found;
  }

  // What the popup shows for video `v`, as the menu would list it: its title and length; then
  // "none" (nothing looked up yet), "pending", "ready" (the filters' chips, "Download best" and
  // each kind's lines, every word made here), "file" (its own plain file: the button's click),
  // or "say" (what the look-up came to, in the menu's words). Text only, never markup.
  function popupMenu(v) {
    const c = describeNow(v);
    const look = lookOf(c);
    const base = {
      title: String((look && look.title) || document.title || "").slice(0, 200),
      sub: headerLine("", mediaOf(v).duration, host.replace(/^www\./, "")),
      ...(status ? { status: { state: status.state, text: status.text } } : {}),
    };
    const words = (q) => ({ words: qualityWords(q, t, true), tip: qualityWords(q, t), size: choiceSize(q, lang) });
    if (c.d.drm) return { ...base, state: "say", text: t("video_drm") };
    if (!look) return { ...base, state: "none" };
    if (look.file) return { ...base, state: "file", lead: t("video_download_best"), top: words(bestOf(look)) };
    if (look.state === "pending") return { ...base, state: "pending", text: t("video_looking") };
    if (look.state === "ready" && Array.isArray(look.choices) && look.choices.length && !look.picked) {
      const m = menuLines(look);
      let n = 0;
      return {
        ...base,
        state: "ready",
        token: look.token || "",
        filters: filterGroups(m.kept),
        lead: t("video_download_best"),
        top: { choice: m.choice, ...words(m.top) },
        best: t("video_best"),
        sections: m.sections.map(({ kind, words: caption, shown }) => ({
          kind,
          words: caption,
          rows: shown.map((i) => {
            const q = m.choices[i];
            const w = lineWords(q, t);
            n += 1;
            return { choice: i, n, q: w.q, f: w.f, size: rowText(q, lang).size, best: q === m.top, ...(q.compatible === true ? { tip: String(q.label ?? "").slice(0, 200) } : {}) };
          }),
        })),
        ...(noticeOf(look) ? { notice: noticeOf(look) } : {}),
      };
    }
    if (look.picked) return { ...base, state: "picked" };
    const a = lookupAction(look, t);
    return { ...base, state: "say", text: a.text || t("video_failed_lookup"), detail: typeof a.detail === "string" ? a.detail.slice(0, 400) : "", ...(noticeOf(look) ? { notice: noticeOf(look) } : {}) };
  }

  // The popup's questions: { look } starts the look-up the button's arrow would (the user opened
  // the popup's page tab), { wait } answers once a running one ended (20 s at most), { act } is a
  // chip ({ filter, value }) or a line ({ choice, token }; { best: true } for "Download best"),
  // picked as in the menu, which shows on the button over the video as a click there would.
  function onPopupVideo(m, sender, sendResponse) {
    // From the extension's own page only (the popup, or the page opened in a tab of its own).
    if (!m || m.type !== "popup-video" || !sender || sender.id !== ext.runtime.id) return false;
    if (!String(sender.url || "").startsWith(ext.runtime.getURL(""))) return false;
    const v = pageVideo();
    if (!v) return false;
    (async () => {
      const act = m.act && typeof m.act === "object" ? m.act : {};
      if (["kind", "type", "codec"].includes(act.filter)) applyFilter(act.filter, typeof act.value === "string" ? act.value : "");
      if (m.look) startLook(describeNow(v), true);
      const picking = (Number.isInteger(act.choice) && act.choice >= 0 && typeof act.token === "string") || act.best === true;
      if (picking) {
        if (video !== v) show(v);
        await download(act.best === true ? null : { choice: act.choice, token: act.token });
        return popupMenu(v);
      }
      const l = lookOf(describeNow(v));
      if (m.wait && l && l.state === "pending" && l.done) await within(l.done, 20000);
      return popupMenu(v);
    })().then(sendResponse, () => sendResponse(null));
    return true; // answered later
  }

  // The extension updated or removed under this page: the button and its listeners go (a fresh
  // copy of this script comes with the new extension).
  function teardown() {
    looks.clear();
    clearTimeout(lookTimer);
    resting.leave();
    cancelAnimationFrame(raf);
    cancelAnimationFrame(scan);
    rewritten.disconnect();
    restyled?.disconnect();
    systemScheme.removeEventListener?.("change", rescheme);
    for (const id of schemeTimers) clearTimeout(id);
    removeEventListener("pointermove", onMove, true);
    if (isDriveFrame) removeEventListener("pointermove", onFrameMove, true);
    if (isDriveViewer) ext.runtime?.onMessage?.removeListener(onDriveFramePointer);
    if (isSubframe) ext.runtime?.onMessage?.removeListener(onTopFullscreen);
    ext.runtime?.onMessage?.removeListener(onPopupVideo);
    for (const ev of FULLSCREEN_EVENTS) document.removeEventListener(ev, onFullscreenChange);
    removeEventListener("pointerdown", onPointerDown, true);
    removeEventListener("focusin", onFocusIn, true);
    removeEventListener("keydown", onKey, true);
    removeEventListener("loadstart", onLoadStart, true);
    removeEventListener("blur", onBlur);
    root.remove();
    never = true;
    allowed = false;
    video = null;
  }
  globalThis.__mdmVideoButton = { alive: () => Boolean(ext.runtime?.id), teardown };
  if (isDriveViewer) {
    ext.runtime?.onMessage?.addListener(onDriveFramePointer);
  }
  if (isSubframe) {
    ext.runtime?.onMessage?.addListener(onTopFullscreen);
  }
  ext.runtime?.onMessage?.addListener(onPopupVideo);
  function onPointerDown(e) {
    if (menuOpen && !e.composedPath().includes(root)) closeMenu();
  }
  // A video with the keyboard's focus, or a player around one (its controls), gets the button
  // too, as the pointer's move over it does (each key there brings it back, #3015); Tab goes from
  // there to the button. Not the focus a click gives (#741): a click that plays or pauses the
  // video shows nothing.
  function onFocusIn(e) {
    if (!(e.target instanceof Element) || e.composedPath().includes(root)) return;
    const t = e.target;
    if (!t.matches(":focus-visible")) return;
    const v =
      t instanceof HTMLMediaElement
        ? t
        : [...t.querySelectorAll("video, audio")].find(eligible) || soundPlayers().find((b) => t.contains(b)) || null;
    if (!v || !eligible(v)) return;
    focusedPlayer = t;
    ask().then(() => {
      if (!allowed) return;
      lastMove = lastKey = Date.now();
      show(v);
    });
  }
  // A key on the focused player brings the button back once it faded or went (#3015), as the
  // pointer's move does. Tab there moves into the button first (shown again if it went); Tab
  // from the button goes back to the player and on from there (its own controls next), as if the
  // button sat at its start.
  let tabOn = 0;
  function onKey(e) {
    lastKey = Date.now();
    const tab = e.key === "Tab" && !e.shiftKey;
    // The Tab that just left the button: on from the player, as the browser goes.
    if (tab && Date.now() - tabOn < 100) {
      tabOn = 0;
      return;
    }
    if (!video || !playerFocused()) return;
    if (allowed && !pill.classList.contains("shown")) show(video);
    if (tab && root.style.getPropertyValue("display") === "block") {
      go.focus();
      e.preventDefault();
    }
  }
  go.addEventListener("keydown", (e) => {
    if (e.key === "Tab" && !e.shiftKey && focusedPlayer && focusedPlayer.isConnected) {
      tabOn = Date.now();
      focusedPlayer.focus();
    }
  });
  function onBlur() {
    hide();
  }

  // The page's events, followed from the first moment (this script runs as the page starts): a
  // player page's own listener that keeps the pointer's moves to itself (stopImmediatePropagation
  // on the window, before any other script could listen) comes after ours, so the button still
  // sees them. The same listener again is no new one: listen() may run again.
  function listen() {
    addEventListener("pointermove", onMove, { capture: true, passive: true });
    if (isDriveFrame) addEventListener("pointermove", onFrameMove, { capture: true, passive: true });
    addEventListener("pointerdown", onPointerDown, { capture: true, passive: true });
    addEventListener("focusin", onFocusIn, true);
    addEventListener("keydown", onKey, true);
    addEventListener("loadstart", onLoadStart, true);
    addEventListener("blur", onBlur);
    for (const ev of FULLSCREEN_EVENTS) document.addEventListener(ev, onFullscreenChange);
  }
  listen();
  // A page that writes a frame of its own anew (document.open, then write: an old embed's way)
  // takes every listener off that frame's window and document, ours too: they are added again
  // once its new page is in.
  const rewritten =
    typeof MutationObserver === "function"
      ? new MutationObserver(() => {
          if (!never) listen();
        })
      : { disconnect() {} };
  rewritten.observe?.(document, { childList: true });
})();
