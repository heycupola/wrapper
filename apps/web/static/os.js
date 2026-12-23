// Select the install tab and Linux download for this computer before the
// rest of the page paints. iPhone and iPad count as macOS, because the CLI
// runs on the computer they pair with.
(function () {
  var platform = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || navigator.userAgent;
  var apple = /mac|iphone|ipad|ipod|ios/i.test(platform);
  var os = apple ? "mac" : /win/i.test(platform) ? "win" : "linux";
  var radio = document.querySelector('#install [name="os"][value="' + os + '"]');
  if (radio) radio.checked = true;

  function setArch(arm) {
    var input = document.querySelector('#install [name="linux"][value="' + (arm ? "arm64" : "x86_64") + '"]');
    if (input) input.checked = true;
  }

  var ua = navigator.userAgent + " " + platform;
  setArch(/aarch64|arm64|\barmv|\barm\b/i.test(ua));

  var data = navigator.userAgentData;
  if (data && data.getHighEntropyValues) {
    data.getHighEntropyValues(["architecture"]).then(function (values) {
      if (values && values.architecture) setArch(/arm|aarch/i.test(values.architecture));
    }).catch(function () {});
  }
})();
