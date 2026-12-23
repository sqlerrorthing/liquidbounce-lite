/** Loads the classes given as arguments, then runs a patched method that needs no libraries. */
public class LoadTargets {
    public static void main(String[] classes) throws Exception {
        for (String name : classes) {
            try {
                Class.forName(name, false, LoadTargets.class.getClassLoader());
            } catch (NoClassDefFoundError missingLibrary) {
                // `Connection` extends a class of Netty. It is patched before that is noticed.
                System.err.println("not linked: " + name);
            }
        }
        var food = new net.minecraft.world.food.FoodData();
        food.setFoodLevel(20);
        System.out.println("fed " + food.hasEnoughFood());
        food.setFoodLevel(2);
        System.out.println("hungry " + food.hasEnoughFood());
    }
}
