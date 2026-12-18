// Small, dependency-free enhancements. The site is fully usable without JS.
(function () {
  "use strict";

  // --- Copy install commands to the clipboard, with a visible confirmation.
  document.querySelectorAll(".copy-btn").forEach(function (button) {
    button.addEventListener("click", async function () {
      const block = button.closest(".code-block");
      const code = block && block.querySelector("code");
      if (!code) return;

      const original = button.textContent;
      try {
        if (!navigator.clipboard) throw new Error("clipboard unavailable");
        await navigator.clipboard.writeText(code.textContent.trim());
        button.textContent = "Copied";
      } catch (_) {
        button.textContent = "Select text";
      }
      window.setTimeout(function () {
        button.textContent = original;
      }, 1600);
    });
  });

  // --- Scroll progress bar: a single accent line at the top.
  const progress = document.getElementById("scroll-progress");
  if (progress) {
    let ticking = false;
    const update = function () {
      const max = document.documentElement.scrollHeight - window.innerHeight;
      const value = max > 0 ? Math.min(1, Math.max(0, window.scrollY / max)) : 0;
      progress.style.transform = "scaleX(" + value + ")";
      ticking = false;
    };
    const onScroll = function () {
      if (!ticking) {
        ticking = true;
        window.requestAnimationFrame(update);
      }
    };
    window.addEventListener("scroll", onScroll, { passive: true });
    window.addEventListener("resize", onScroll);
    update();
  }

  // --- Reveal elements as they enter the viewport.
  const reveals = Array.prototype.slice.call(document.querySelectorAll(".reveal"));
  if (reveals.length) {
    if ("IntersectionObserver" in window) {
      const revealObserver = new IntersectionObserver(
        function (entries) {
          entries.forEach(function (entry) {
            if (entry.isIntersecting) {
              entry.target.classList.add("in-view");
              revealObserver.unobserve(entry.target);
            }
          });
        },
        { rootMargin: "0px 0px -8% 0px", threshold: 0.06 }
      );
      reveals.forEach(function (target) {
        revealObserver.observe(target);
      });
    } else {
      reveals.forEach(function (target) {
        target.classList.add("in-view");
      });
    }
  }

  // --- Header navigation: mark the section currently in view.
  const links = Array.prototype.slice.call(
    document.querySelectorAll(".site-nav a[href^='#']")
  );
  const targets = links
    .map(function (link) {
      return document.querySelector(link.getAttribute("href"));
    })
    .filter(Boolean);

  if ("IntersectionObserver" in window && targets.length) {
    const observer = new IntersectionObserver(
      function (entries) {
        entries.forEach(function (entry) {
          if (!entry.isIntersecting) return;
          links.forEach(function (link) {
            const active = link.getAttribute("href") === "#" + entry.target.id;
            link.classList.toggle("active", active);
            if (active) link.setAttribute("aria-current", "true");
            else link.removeAttribute("aria-current");
          });
        });
      },
      { rootMargin: "-35% 0px -55% 0px" }
    );
    targets.forEach(function (target) {
      observer.observe(target);
    });
  }

  // --- Screenshot lightbox: click any screenshot to zoom, arrows to browse.
  const dialog = document.getElementById("lightbox");
  const dialogImage = document.getElementById("lightbox-image");
  const dialogCaption = document.getElementById("lightbox-caption");
  const openers = Array.prototype.slice.call(
    document.querySelectorAll("[data-gallery-open]")
  );

  if (dialog && dialogImage && dialogCaption && openers.length && dialog.showModal) {
    const shots = openers.map(function (button) {
      const img = button.querySelector("img");
      return {
        src: img ? img.getAttribute("src") : "",
        alt: img ? img.getAttribute("alt") || "" : "",
        title: button.getAttribute("data-title") || "",
        opener: button,
      };
    });
    let current = 0;

    const render = function (index) {
      current = (index + shots.length) % shots.length;
      const shot = shots[current];
      dialogImage.src = shot.src;
      dialogImage.alt = shot.alt;
      dialogCaption.textContent = shot.title;
    };

    openers.forEach(function (button, index) {
      button.addEventListener("click", function () {
        render(index);
        dialog.showModal();
      });
    });

    dialog.querySelectorAll("[data-lightbox-close]").forEach(function (button) {
      button.addEventListener("click", function () {
        dialog.close();
      });
    });

    dialog.querySelectorAll("[data-lightbox-prev]").forEach(function (button) {
      button.addEventListener("click", function () {
        render(current - 1);
      });
    });

    dialog.querySelectorAll("[data-lightbox-next]").forEach(function (button) {
      button.addEventListener("click", function () {
        render(current + 1);
      });
    });

    dialog.addEventListener("click", function (event) {
      if (event.target === dialog) dialog.close();
    });

    dialog.addEventListener("keydown", function (event) {
      if (event.key === "ArrowLeft") {
        event.preventDefault();
        render(current - 1);
      } else if (event.key === "ArrowRight") {
        event.preventDefault();
        render(current + 1);
      }
    });

    dialog.addEventListener("close", function () {
      const opener = shots[current] && shots[current].opener;
      if (opener) opener.focus();
    });
  }
})();
