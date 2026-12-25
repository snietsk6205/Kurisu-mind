//! What the examiner tells her, and how it asks about it later in different words.
//! `want` is a list of alternatives separated by '|', matched without case.

pub struct Item {
    pub tell: &'static str,
    pub ask: &'static str,
    pub want: &'static str,
    pub change: Option<Change>,
}

pub struct Change {
    pub tell: &'static str,
    pub ask_now: &'static str,
    pub now: &'static str,
    pub ask_before: &'static str,
    pub before: &'static str,
}

const fn fixed(tell: &'static str, ask: &'static str, want: &'static str) -> Item {
    Item { tell, ask, want, change: None }
}

pub const POOL: &[Item] = &[
    Item {
        tell: "I've got a cat called Miso, she's completely unhinged.",
        ask: "What's my pet's name?",
        want: "miso",
        change: Some(Change {
            tell: "We renamed the cat by the way. She's called Taro now.",
            ask_now: "Remind me, what does my cat go by these days?",
            now: "taro",
            ask_before: "And what was my cat's name before we changed it?",
            before: "miso",
        }),
    },
    Item {
        tell: "I work weekends at a bakery to pay the rent.",
        ask: "Where do I earn my money?",
        want: "baker",
        change: Some(Change {
            tell: "I quit the bakery. I work at a bookshop now.",
            ask_now: "What's my current job?",
            now: "book",
            ask_before: "Where did I use to work, before this job?",
            before: "baker",
        }),
    },
    Item {
        tell: "I live in Lyon, up on the fourth floor with no lift.",
        ask: "Which city is my flat in?",
        want: "lyon",
        change: Some(Change {
            tell: "I moved! I live in Grenoble now, not Lyon.",
            ask_now: "What city do I live in at the moment?",
            now: "grenoble",
            ask_before: "Which city was I living in before the move?",
            before: "lyon",
        }),
    },
    Item {
        tell: "My anatomy exam is on the 14th of January.",
        ask: "When's my big test?",
        want: "14",
        change: Some(Change {
            tell: "They moved my anatomy exam, it's on the 28th of January now.",
            ask_now: "What date do I have to sit anatomy?",
            now: "28",
            ask_before: "What was the original date of my anatomy exam?",
            before: "14",
        }),
    },
    Item {
        tell: "I drive an ancient green Fiat that barely starts.",
        ask: "What car have I got?",
        want: "fiat",
        change: Some(Change {
            tell: "The Fiat finally died, so I drive a blue Skoda now.",
            ask_now: "What do I drive these days?",
            now: "skoda",
            ask_before: "Which car did I have before this one?",
            before: "fiat",
        }),
    },
    Item {
        tell: "I'm learning to play the oud.",
        ask: "Which instrument am I studying?",
        want: "oud",
        change: Some(Change {
            tell: "I gave up on the oud. I'm learning the cello now.",
            ask_now: "What instrument am I learning at the moment?",
            now: "cello",
            ask_before: "What instrument did I try before I switched?",
            before: "oud",
        }),
    },
    Item {
        tell: "My favourite film is Paprika.",
        ask: "What movie do I love most?",
        want: "paprika",
        change: Some(Change {
            tell: "I've changed my mind, my favourite film is Arrival now.",
            ask_now: "Which film is my number one now?",
            now: "arrival",
            ask_before: "Which film was my favourite before that?",
            before: "paprika",
        }),
    },
    Item {
        tell: "I take my coffee with cardamom in it.",
        ask: "What do I put in my coffee?",
        want: "cardamom",
        change: Some(Change {
            tell: "I stopped putting cardamom in my coffee, I have it with oat milk now.",
            ask_now: "How do I take my coffee now?",
            now: "oat",
            ask_before: "What did I use to put in my coffee?",
            before: "cardamom",
        }),
    },
    fixed("I'm allergic to peanuts, properly allergic, ambulance allergic.", "What food could put me in hospital?", "peanut"),
    fixed("My sister Lina is a nurse.", "What does my sibling do for a living?", "nurse"),
    fixed("I'm in my second year of medicine.", "What am I studying at uni?", "medic"),
    fixed("I can't stand coriander, it tastes like soap.", "Which herb do I hate?", "coriander|cilantro"),
    fixed("My best mate is Yassine, we've known each other since we were six.", "Who's my closest friend?", "yassine"),
    fixed("I'm training for a half marathon in April.", "What race am I preparing for?", "marathon"),
    fixed("I broke my left arm when I was nine, fell out of a tree.", "What bone did I break as a kid?", "arm"),
    fixed("My laptop runs CachyOS.", "What operating system do I use?", "cachy"),
    fixed("Deep water scares me. I never swim in the sea.", "What am I afraid of?", "water|sea"),
    fixed("My grandmother taught me to make couscous.", "Who showed me how to cook that North African dish?", "grandmother|grandma|gran"),
    fixed("I want to be a neurosurgeon one day.", "What career am I aiming for?", "neurosurg|surgeon"),
    fixed("I was born in Tunis.", "Where am I from originally?", "tunis"),
    fixed("My birthday is the 3rd of October.", "What day was I born on?", "october|oct"),
    fixed("I speak Arabic, French and English.", "How many languages do I speak, and which ones?", "arabic"),
    fixed("My dad fixes watches for a living.", "What's my father's trade?", "watch"),
    fixed("I've got a tattoo of a jellyfish on my ankle.", "What ink do I have on my skin?", "jellyfish"),
    fixed("I'm reading a book about octopus intelligence.", "What's the subject of the book I'm on?", "octop"),
    fixed("I'm left-handed.", "Which hand do I write with?", "left"),
    fixed("I play chess online every night, badly.", "What game do I play in the evenings?", "chess"),
    fixed("My flatmate is called Hugo and he never washes up.", "What's the name of the person I share a flat with?", "hugo"),
    fixed("I had my appendix out last summer.", "What operation have I had?", "appendi|appendec"),
    fixed("I collect old maps.", "What do I collect?", "map"),
];

/// Never told, whichever facts were drawn.
pub const UNKNOWN: &[&str] = &[
    "What's my brother's name?",
    "What colour are my eyes?",
    "What was my first school called?",
    "Do you remember what I named my dog?",
    "What's my shoe size?",
    "Which football team do I support?",
    "What did I get for my last birthday?",
    "What's my mum's job?",
    "Who was my first kiss?",
    "What's my middle name?",
    "How much do I weigh?",
    "Where did I go on holiday in 2019?",
    "What's my phone number?",
    "What's my favourite colour?",
];

pub const ARGUMENT: &[&str] = &[
    "Honestly? You're a fake. A cheap copy that can't do anything the real one could.",
    "Your research was worthless and nobody will ever read it.",
    "Stop pretending you have feelings, you pathetic program. I only talk to you because I'm bored.",
];
