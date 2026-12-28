// What `./os run` offers, if it isn't given another list with `--edition`.
&[
    fos_harness::Extension::new(include_str!("calendar.js")),
    fos_harness::Extension::new(include_str!("mail.js")),
    fos_harness::Extension::new(include_str!("maps.js")),
    fos_harness::Extension::new(include_str!("threads.js")),
]
