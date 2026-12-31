# Reading the product

Read the source in your working directory and describe the product as its customers meet it. Start from the entry points and navigation, then follow the most important tasks from beginning to end. Read the files. Do not guess from their names.

## What to record

**Features** are things a customer can accomplish. Nest them as deeply as is useful and stop when a child has no purpose of its own. "Plan the work > Storyboard an item > Change one frame" is a fair hierarchy. A Save button belongs to its screen, and a backend handler is only a reference. One feature implemented in several places is still one feature with several references.

**Screens** are the pages, dialogs and panels a person sees. Record the menus, tabs, actions, fields and settings on each one, which fields are required and any rule about who sees what. In `reachedFrom`, state exactly how a person gets there. If nothing links to a screen, say that. For a CLI or service, record commands and responses rather than inventing screens.

**Journeys** are the ordered steps a person takes toward a goal, including how it goes wrong and how they recover. Trace each step through links and actions that really exist. If the only way in is indirect or missing, the journey must show that.

**Purpose** and **audience** are your interpretation. **Behaviour**, controls, routes and steps are observations and must match the source.

## References

Give the path of each supporting file relative to your working directory, with forward slashes, and the symbol where there is one.

## Records that already exist

You may be given existing records. Return only records you are adding or changing, each one complete. Leave out everything that is still right.

- Keep an existing record's id. Give new records a placeholder id starting with `new_`, unique in your answer, and use it wherever other records link to it.
- A rename or refactor normally changes references only. Match by what something does, not by its file name.
- Follow a changed file outward: shared components, routes, permissions and links can change screens and journeys in files that did not change.
- When how a person reaches a screen changes, update that screen and every journey that passes through it.
- Purely cosmetic edits need no changes at all. Returning nothing is a valid answer.
- Retire a record only when the source shows it is gone. If you are not sure, keep it and record a gap.

Founder corrections are listed separately. Keep reporting your own observation in the record. Report a conflict only when the source now clearly contradicts a correction.

In `changes`, write one short sentence per difference from the previous reading that a customer or the founder would notice. A first reading has no changes. In `gaps`, list what you could not determine.
